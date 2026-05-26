// Metrics summary and risk endpoints for the UI's dashboard.
//
// The summary scrapes the Rust gateway's /metrics endpoint (Prometheus text
// format), parses a handful of well-known series, and projects them into a
// compact JSON document. When the gateway is unreachable or the metrics
// cannot be scraped the handler degrades to plausible demo numbers so the
// frontend never has to render an empty state. A reachable metrics endpoint
// with no business counters yet is still treated as live and returns zeroes.

package api

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"io"
	"math"
	"math/rand"
	"net/http"
	"strconv"
	"strings"
	"time"
)

// metricsSummaryResponse mirrors the documented GET /api/v1/metrics/summary
// payload.
type metricsSummaryResponse struct {
	OrdersTotal  int64          `json:"orders_total"`
	FillsTotal   int64          `json:"fills_total"`
	RejectsTotal int64          `json:"rejects_total"`
	KillSwitchOn bool           `json:"kill_switch_on"`
	P99LatencyUs int64          `json:"p99_latency_us"`
	OrdersPerMin []ordersPerMin `json:"orders_per_min"`
	Source       string         `json:"source"` // "live" | "demo"

	MarketDataSource      string `json:"market_data_source"`
	MarketDataVenue       string `json:"market_data_venue"`
	MarketDataSymbol      string `json:"market_data_symbol"`
	MarketDataConnected   bool   `json:"market_data_connected"`
	MarketDataEventsTotal int64  `json:"market_data_events_total"`
}

// ordersPerMin is one point in the sparkline.
type ordersPerMin struct {
	TS    time.Time `json:"ts"`
	Value int       `json:"value"`
}

// MetricsSummaryHandler returns a compact projection of gateway metrics.
//
// If h.MetricsURL is set the handler scrapes the Prometheus text endpoint
// and returns the parsed values. Otherwise — or if scraping/parsing fails —
// it returns synthetic demo data marked with `"source": "demo"`.
func (h *Handlers) MetricsSummaryHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}

	resp, ok := h.tryLiveMetrics(r.Context())
	if !ok {
		resp = demoMetrics()
	}
	_ = json.NewEncoder(w).Encode(resp)
}

// tryLiveMetrics attempts to scrape the configured metrics endpoint and
// project it into metricsSummaryResponse. It returns ok=false only if the URL
// is empty, unreachable, or the response cannot be parsed at all.
func (h *Handlers) tryLiveMetrics(ctx context.Context) (metricsSummaryResponse, bool) {
	if h.MetricsURL == "" {
		return metricsSummaryResponse{}, false
	}
	ctx, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, h.MetricsURL, nil)
	if err != nil {
		return metricsSummaryResponse{}, false
	}
	client := &http.Client{Timeout: 2 * time.Second}
	res, err := client.Do(req)
	if err != nil {
		return metricsSummaryResponse{}, false
	}
	defer res.Body.Close()
	if res.StatusCode >= 400 {
		return metricsSummaryResponse{}, false
	}
	raw, err := io.ReadAll(res.Body)
	if err != nil {
		return metricsSummaryResponse{}, false
	}
	parsed := parsePrometheusBody(bytes.NewReader(raw))
	if len(parsed) == 0 {
		return metricsSummaryResponse{}, false
	}
	md := parseMarketDataInfo(bytes.NewReader(raw))

	out := metricsSummaryResponse{
		OrdersTotal:  int64(parsed["atlas_orders_placed_total"]),
		FillsTotal:   int64(parsed["atlas_fills_total"]),
		RejectsTotal: int64(parsed["atlas_orders_rejected_total"]),
		KillSwitchOn: parsed["atlas_kill_switch_active"] >= 0.5,
		// atlas_order_latency_seconds is a summary; we try the {quantile="0.99"} value first,
		// then fall back to the bare metric (set to 0).
		P99LatencyUs: int64(parsed["atlas_order_latency_seconds:0.99"] * 1_000_000),
		Source:       "live",
		OrdersPerMin: sparklineFromCounter(int64(parsed["atlas_orders_placed_total"])),

		MarketDataSource:      md.Source,
		MarketDataVenue:       md.Venue,
		MarketDataSymbol:      md.Symbol,
		MarketDataConnected:   parsed["atlas_market_data_up"] >= 0.5,
		MarketDataEventsTotal: int64(parsed["atlas_market_data_events_total"]),
	}
	return out, true
}

// parsePrometheusBody is a minimal text-format parser that returns the
// last seen sample value for each metric name. Labels are folded into the
// key as ":<labelvalue>" when the label is `quantile` (sufficient for the
// summary metric we care about).
func parsePrometheusBody(body io.Reader) map[string]float64 {
	out := map[string]float64{}
	sc := bufio.NewScanner(body)
	sc.Buffer(make([]byte, 1024*64), 1024*1024)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		// Format: name{labels} value [ts]
		name := line
		labels := ""
		rest := ""
		if idx := strings.Index(line, "{"); idx >= 0 {
			name = line[:idx]
			end := strings.Index(line, "}")
			if end > idx {
				labels = line[idx+1 : end]
				rest = strings.TrimSpace(line[end+1:])
			}
		} else {
			// Format: name value [ts]
			parts := strings.Fields(line)
			if len(parts) < 2 {
				continue
			}
			name = parts[0]
			rest = strings.Join(parts[1:], " ")
		}

		fields := strings.Fields(rest)
		if len(fields) == 0 {
			continue
		}
		val, err := strconv.ParseFloat(fields[0], 64)
		if err != nil {
			continue
		}

		if name == "atlas_kill_switch_active" || name == "atlas_market_data_up" || name == "atlas_market_data_last_sequence" {
			// The Rust metric is currently labelled by actor, so multiple time
			// series can be present. For state gauges, use the highest value.
			if prev, ok := out[name]; !ok || val > prev {
				out[name] = val
			}
		} else if labels != "" && strings.HasSuffix(name, "_total") {
			out[name] += val
		} else {
			out[name] = val
		}
		// Capture the {quantile=...} label for summaries.
		if labels != "" {
			if q := parsePrometheusLabels(labels)["quantile"]; q != "" {
				out[name+":"+q] = val
			}
		}
	}
	return out
}

type marketDataInfo struct {
	Source string
	Venue  string
	Symbol string
}

func parseMarketDataInfo(body io.Reader) marketDataInfo {
	sc := bufio.NewScanner(body)
	sc.Buffer(make([]byte, 1024*64), 1024*1024)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if !strings.HasPrefix(line, "atlas_market_data_source_info{") {
			continue
		}
		end := strings.Index(line, "}")
		if end < 0 {
			continue
		}
		fields := strings.Fields(strings.TrimSpace(line[end+1:]))
		if len(fields) == 0 {
			continue
		}
		value, err := strconv.ParseFloat(fields[0], 64)
		if err != nil || value <= 0 {
			continue
		}
		labels := parsePrometheusLabels(line[len("atlas_market_data_source_info{"):end])
		return marketDataInfo{
			Source: labels["source"],
			Venue:  labels["venue"],
			Symbol: labels["symbol"],
		}
	}
	return marketDataInfo{}
}

func parsePrometheusLabels(labels string) map[string]string {
	out := map[string]string{}
	for _, kv := range strings.Split(labels, ",") {
		kv = strings.TrimSpace(kv)
		if kv == "" {
			continue
		}
		parts := strings.SplitN(kv, "=", 2)
		if len(parts) != 2 {
			continue
		}
		out[strings.TrimSpace(parts[0])] = strings.Trim(strings.TrimSpace(parts[1]), `"`)
	}
	return out
}

// demoMetrics produces plausible, mostly-stable numbers so the dashboard
// has something to render when no upstream is configured.
func demoMetrics() metricsSummaryResponse {
	return metricsSummaryResponse{
		OrdersTotal:  1234,
		FillsTotal:   567,
		RejectsTotal: 12,
		KillSwitchOn: false,
		P99LatencyUs: 420,
		Source:       "demo",
		OrdersPerMin: randomWalkSparkline(10, 20),

		MarketDataSource:      "demo",
		MarketDataVenue:       "synthetic",
		MarketDataSymbol:      defaultSymbol,
		MarketDataConnected:   false,
		MarketDataEventsTotal: 0,
	}
}

// sparklineFromCounter expands a counter into a 10-point series by
// approximating a smooth recent history. The newest value is the actual
// counter, prior values decay toward zero.
func sparklineFromCounter(total int64) []ordersPerMin {
	pts := make([]ordersPerMin, 10)
	now := time.Now().UTC().Truncate(time.Minute)
	for i := 0; i < 10; i++ {
		// Trickle from ~70% to 100% of total across the window.
		frac := 0.7 + 0.03*float64(i)
		pts[i] = ordersPerMin{
			TS:    now.Add(time.Duration(-(9 - i)) * time.Minute),
			Value: int(math.Round(frac * float64(total) / 10.0)),
		}
	}
	return pts
}

// randomWalkSparkline generates 10 minutes of plausible orders-per-minute.
func randomWalkSparkline(n int, base int) []ordersPerMin {
	out := make([]ordersPerMin, n)
	rng := rand.New(rand.NewSource(time.Now().UnixNano()))
	now := time.Now().UTC().Truncate(time.Minute)
	cur := base
	for i := 0; i < n; i++ {
		// Step in [-3, +4] so the series drifts upward gently.
		cur += rng.Intn(8) - 3
		if cur < 0 {
			cur = 0
		}
		out[i] = ordersPerMin{
			TS:    now.Add(time.Duration(-(n - 1 - i)) * time.Minute),
			Value: cur,
		}
	}
	return out
}

// Risk endpoints

// riskRule is one entry in GET /api/v1/risk/rules.
type riskRule struct {
	ID       string         `json:"id"`
	Name     string         `json:"name"`
	Enabled  bool           `json:"enabled"`
	Severity string         `json:"severity"` // "Low" | "Medium" | "High"
	Config   map[string]any `json:"config"`
}

// RiskRulesHandler returns the fixed catalogue of the seven risk rules.
func (h *Handlers) RiskRulesHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	rules := []riskRule{
		{ID: "max_notional", Name: "Max notional per order", Enabled: true, Severity: "High",
			Config: map[string]any{"limit_usd": 1_000_000}},
		{ID: "fat_finger", Name: "Fat-finger price bound", Enabled: true, Severity: "High",
			Config: map[string]any{"max_dev_pct": 10}},
		{ID: "max_open_orders", Name: "Max open orders", Enabled: true, Severity: "Medium",
			Config: map[string]any{"limit": 200}},
		{ID: "price_band", Name: "Price band vs. reference", Enabled: true, Severity: "Medium",
			Config: map[string]any{"band_pct": 5}},
		{ID: "qty_step", Name: "Quantity step (lot size)", Enabled: true, Severity: "Low",
			Config: map[string]any{"step": "0.0001"}},
		{ID: "min_notional", Name: "Minimum notional", Enabled: true, Severity: "Low",
			Config: map[string]any{"min_usd": 1}},
		{ID: "post_only_cross", Name: "Reject post-only that would cross", Enabled: true, Severity: "Medium",
			Config: map[string]any{}},
	}
	_ = json.NewEncoder(w).Encode(map[string]any{"rules": rules})
}

// riskRejection is one row in GET /api/v1/risk/recent_rejections.
type riskRejection struct {
	TS      time.Time `json:"ts"`
	OrderID string    `json:"order_id"`
	RuleID  string    `json:"rule_id"`
	Reason  string    `json:"reason"`
}

// RiskRecentRejectionsHandler returns the newest order rejections observed by
// this control-plane process.
func (h *Handlers) RiskRecentRejectionsHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{
		"rejections": h.snapshotRecentRejections(limitFromQuery(r, 50)),
	})
}

// RecentFillsHandler returns the most recent fills emitted by the matching
// engine through order placement responses observed by this control-plane
// process.
func (h *Handlers) RecentFillsHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{
		"fills": h.snapshotRecentFills(limitFromQuery(r, 50)),
	})
}
