package api

import (
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"strconv"
	"strings"
	"time"
)

type quantResearchSource struct {
	ID          string  `json:"id"`
	Label       string  `json:"label"`
	Kind        string  `json:"kind"`
	Symbol      string  `json:"symbol"`
	Venue       string  `json:"venue"`
	Weight      float64 `json:"weight"`
	Description string  `json:"description"`
}

type quantResearchPoint struct {
	Step                         int     `json:"step"`
	TS                           string  `json:"ts"`
	Label                        string  `json:"label"`
	SourceID                     string  `json:"source_id"`
	SourceLabel                  string  `json:"source_label"`
	Regime                       string  `json:"regime"`
	Mid                          float64 `json:"mid"`
	ReturnBps                    float64 `json:"return_bps"`
	RealizedVolBps               float64 `json:"realized_vol_bps"`
	SpreadBps                    float64 `json:"spread_bps"`
	Imbalance                    float64 `json:"imbalance"`
	LiquidityScore               float64 `json:"liquidity_score"`
	ToxicityScore                float64 `json:"toxicity_score"`
	CallbackBps                  float64 `json:"callback_bps"`
	DrawdownBps                  float64 `json:"drawdown_bps"`
	TWAPBps                      float64 `json:"twap_bps"`
	VWAPBps                      float64 `json:"vwap_bps"`
	AvellanedaStoikovBps         float64 `json:"avellaneda_stoikov_bps"`
	RLCallbackGuardBps           float64 `json:"rl_callback_guard_bps"`
	TWAPDrawdownBps              float64 `json:"twap_drawdown_bps"`
	VWAPDrawdownBps              float64 `json:"vwap_drawdown_bps"`
	AvellanedaStoikovDrawdownBps float64 `json:"avellaneda_stoikov_drawdown_bps"`
	RLCallbackGuardDrawdownBps   float64 `json:"rl_callback_guard_drawdown_bps"`
}

type quantResearchStrategy struct {
	SourceID           string  `json:"source_id"`
	SourceLabel        string  `json:"source_label"`
	Name               string  `json:"name"`
	Family             string  `json:"family"`
	LastBps            float64 `json:"last_bps"`
	PnlBps             float64 `json:"pnl_bps"`
	MaxDrawdownBps     float64 `json:"max_drawdown_bps"`
	Sharpe             float64 `json:"sharpe"`
	Sortino            float64 `json:"sortino"`
	Calmar             float64 `json:"calmar"`
	HitRate            float64 `json:"hit_rate"`
	Turnover           float64 `json:"turnover"`
	CallbackCaptureBps float64 `json:"callback_capture_bps"`
	CallbackEvents     int     `json:"callback_events"`
}

type quantCallbackEvent struct {
	SourceID         string  `json:"source_id"`
	SourceLabel      string  `json:"source_label"`
	Regime           string  `json:"regime"`
	StartStep        int     `json:"start_step"`
	TroughStep       int     `json:"trough_step"`
	RecoveryStep     int     `json:"recovery_step"`
	DurationSteps    int     `json:"duration_steps"`
	DepthBps         float64 `json:"depth_bps"`
	RecoveryBps      float64 `json:"recovery_bps"`
	SpreadAtTrough   float64 `json:"spread_at_trough_bps"`
	ToxicityAtTrough float64 `json:"toxicity_at_trough"`
	Action           string  `json:"action"`
}

type quantResearchSummary struct {
	MaxCallbackBps     float64 `json:"max_callback_bps"`
	WorstSourceID      string  `json:"worst_source_id"`
	WorstSourceLabel   string  `json:"worst_source_label"`
	BestStrategy       string  `json:"best_strategy"`
	BestStrategyPnlBps float64 `json:"best_strategy_pnl_bps"`
	RLGuardDrawdownBps float64 `json:"rl_guard_drawdown_bps"`
	CallbackEvents     int     `json:"callback_events"`
	DataSourceCount    int     `json:"data_source_count"`
}

type quantResearchResponse struct {
	Symbol           string                  `json:"symbol"`
	TS               string                  `json:"ts"`
	HorizonSteps     int                     `json:"horizon_steps"`
	MarketDataSource string                  `json:"market_data_source"`
	MarketDataVenue  string                  `json:"market_data_venue"`
	MarketConnected  bool                    `json:"market_connected"`
	Sources          []quantResearchSource   `json:"sources"`
	Points           []quantResearchPoint    `json:"points"`
	Strategies       []quantResearchStrategy `json:"strategies"`
	CallbackEvents   []quantCallbackEvent    `json:"callback_events"`
	Summary          quantResearchSummary    `json:"summary"`
}

type researchScenario struct {
	source      quantResearchSource
	regime      string
	beta        float64
	vol         float64
	drift       float64
	shock       float64
	recovery    float64
	spreadMult  float64
	liquidity   float64
	shockCenter float64
}

type researchStrategyState struct {
	name     string
	family   string
	equity   float64
	peak     float64
	maxDD    float64
	turnover float64
	returns  []float64
}

// QuantResearchHandler returns dynamic research curves focused on callback/drawdown behavior.
func (h *Handlers) QuantResearchHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	symbol := normalizeSymbol(r.URL.Query().Get("symbol"))
	if symbol == "" {
		symbol = defaultSymbol
	}
	if !isSupportedQuantSymbol(symbol) {
		http.Error(w, fmt.Sprintf("unsupported symbol: %s", symbol), http.StatusBadRequest)
		return
	}
	horizon := parseBoundedInt(r.URL.Query().Get("horizon"), 240, 60, 720)
	seed := parseResearchSeed(r.URL.Query().Get("seed"), time.Now())

	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	snap, err := h.fetchBookSnapshot(ctx, defaultSymbol, 100)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	micro, err := computeMicrostructure(symbol, timestampToRFC3339(snap.Ts), pbLevels(snap.Bids), pbLevels(snap.Asks), 50, 1)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	metrics, ok := h.tryLiveMetrics(r.Context())
	if !ok {
		metrics = demoMetrics()
	}
	out := buildQuantResearch(symbol, micro, metrics, horizon, seed, time.Now().UTC())
	_ = json.NewEncoder(w).Encode(out)
}

func buildQuantResearch(symbol string, micro microstructureResponse, metrics metricsSummaryResponse, horizon int, seed int64, now time.Time) quantResearchResponse {
	horizon = clampInt(horizon, 60, 720, 240)
	if now.IsZero() {
		now = time.Now().UTC()
	}
	venue := firstNonEmpty(metrics.MarketDataVenue, metrics.MarketDataSource, "local")
	source := firstNonEmpty(metrics.MarketDataSource, "synthetic")
	scenarios := researchScenarios(symbol, source, venue)

	points := make([]quantResearchPoint, 0, len(scenarios)*horizon)
	strategies := make([]quantResearchStrategy, 0, len(scenarios)*4)
	events := make([]quantCallbackEvent, 0, len(scenarios)*2)

	for i, scenario := range scenarios {
		srcPoints, srcStrategies, srcEvents := buildScenarioResearch(scenario, micro, horizon, seed+int64(i*97), now)
		points = append(points, srcPoints...)
		strategies = append(strategies, srcStrategies...)
		events = append(events, srcEvents...)
	}

	summary := summarizeResearch(strategies, events)
	return quantResearchResponse{
		Symbol:           symbol,
		TS:               now.Format(time.RFC3339Nano),
		HorizonSteps:     horizon,
		MarketDataSource: source,
		MarketDataVenue:  venue,
		MarketConnected:  metrics.MarketDataConnected,
		Sources:          scenarioSources(scenarios),
		Points:           points,
		Strategies:       strategies,
		CallbackEvents:   events,
		Summary:          summary,
	}
}

func researchScenarios(symbol, source, venue string) []researchScenario {
	liveLabel := fmt.Sprintf("%s live L2", stringsTitle(firstNonEmpty(source, "local")))
	return []researchScenario{
		{
			source: quantResearchSource{
				ID:          "live_l2",
				Label:       liveLabel,
				Kind:        "live_l2",
				Symbol:      symbol,
				Venue:       venue,
				Weight:      0.40,
				Description: "Current order-gateway book, spread, imbalance, and depth.",
			},
			regime: "live_microstructure", beta: 1.0, vol: 0.55, drift: 0.015, shock: -7.5, recovery: 5.0, spreadMult: 1.0, liquidity: 82, shockCenter: 0.42,
		},
		{
			source: quantResearchSource{
				ID:          "eth_beta_proxy",
				Label:       "ETH beta proxy",
				Kind:        "cross_asset_proxy",
				Symbol:      "ETH-USD proxy",
				Venue:       "derived",
				Weight:      0.20,
				Description: "Cross-asset beta proxy derived from BTC live microstructure.",
			},
			regime: "cross_asset_beta", beta: 1.35, vol: 0.90, drift: 0.005, shock: -12.0, recovery: 9.0, spreadMult: 1.6, liquidity: 70, shockCenter: 0.35,
		},
		{
			source: quantResearchSource{
				ID:          "synthetic_vol_break",
				Label:       "Synthetic vol break",
				Kind:        "synthetic_stress",
				Symbol:      symbol,
				Venue:       "simulated",
				Weight:      0.25,
				Description: "High-volatility stress path with clustered order-flow toxicity.",
			},
			regime: "volatility_break", beta: 1.70, vol: 1.35, drift: -0.010, shock: -22.0, recovery: 15.0, spreadMult: 2.4, liquidity: 58, shockCenter: 0.48,
		},
		{
			source: quantResearchSource{
				ID:          "replay_liquidity_gap",
				Label:       "Replay liquidity gap",
				Kind:        "replay_shock",
				Symbol:      symbol,
				Venue:       "local_replay",
				Weight:      0.15,
				Description: "Replay-style gap where visible depth disappears before recovery.",
			},
			regime: "liquidity_gap_callback", beta: 1.15, vol: 0.75, drift: -0.005, shock: -30.0, recovery: 21.0, spreadMult: 3.2, liquidity: 46, shockCenter: 0.28,
		},
	}
}

func scenarioSources(scenarios []researchScenario) []quantResearchSource {
	out := make([]quantResearchSource, 0, len(scenarios))
	for _, scenario := range scenarios {
		out = append(out, scenario.source)
	}
	return out
}

func buildScenarioResearch(s researchScenario, micro microstructureResponse, horizon int, seed int64, now time.Time) ([]quantResearchPoint, []quantResearchStrategy, []quantCallbackEvent) {
	price := math.Max(micro.Mid, 1)
	price *= 1 + 0.0008*math.Sin(float64(seed%997))
	pricePeak := price
	rollingReturns := make([]float64, 0, 32)

	states := []researchStrategyState{
		{name: "TWAP", family: "baseline", peak: 0, turnover: 1.00},
		{name: "VWAP", family: "baseline", peak: 0, turnover: 1.18},
		{name: "Avellaneda-Stoikov", family: "market_making", peak: 0, turnover: 1.46},
		{name: "RL callback guard", family: "rl_control", peak: 0, turnover: 0.82},
	}

	points := make([]quantResearchPoint, 0, horizon)
	maxCallbackForSource := 0.0
	callbackCapture := 0.0
	for step := 0; step < horizon; step++ {
		phase := float64(step) / math.Max(1, float64(horizon-1))
		noise := deterministicWave(float64(step), float64(seed), s.vol)
		shock := s.shock * math.Exp(-math.Pow((phase-s.shockCenter)/0.045, 2))
		rebound := s.recovery * math.Exp(-math.Pow((phase-(s.shockCenter+0.13))/0.070, 2))
		microTilt := s.beta * micro.Imbalance * 0.42
		returnBps := s.drift + noise + shock + rebound + microTilt
		price *= 1 + returnBps/10_000
		price = math.Max(price, 1)
		if price > pricePeak {
			pricePeak = price
		}
		callbackBps := safeBps(pricePeak-price, pricePeak)
		if callbackBps > maxCallbackForSource {
			maxCallbackForSource = callbackBps
		}
		rollingReturns = append(rollingReturns, returnBps)
		if len(rollingReturns) > 24 {
			rollingReturns = rollingReturns[1:]
		}
		realizedVol := stddev(rollingReturns) * math.Sqrt(24)
		spread := math.Max(0.001, micro.SpreadBps*s.spreadMult+callbackBps*0.026+math.Abs(returnBps)*0.045)
		toxicity := clampFloat(math.Abs(micro.Imbalance)*0.45+callbackBps/90+spread/38+math.Max(0, -returnBps)/75, 0, 1)
		liquidity := clampFloat(s.liquidity-callbackBps*0.62-spread*2.3+math.Min(18, (micro.BidDepth+micro.AskDepth)*1.5), 0, 100)

		twapRet := returnBps*0.16 - spread*0.040 - toxicity*0.75
		vwapRet := returnBps*(0.13+liquidity/850) - spread*0.034 - math.Max(0, -returnBps)*toxicity*0.040
		asRet := -returnBps*0.055 + spread*0.105 - toxicity*0.24 - math.Abs(micro.Imbalance)*0.035
		rlRet := returnBps*0.11 - spread*0.024 - toxicity*0.10
		if callbackBps > 6 && returnBps < 0 {
			rlRet += -returnBps * 0.55
			callbackCapture += -returnBps * 0.55
		}
		if callbackBps > 6 && returnBps > 0 {
			rlRet += returnBps * 0.30
			callbackCapture += returnBps * 0.18
		}

		returns := []float64{twapRet, vwapRet, asRet, rlRet}
		drawdowns := make([]float64, len(states))
		for i := range states {
			states[i].equity += returns[i]
			states[i].returns = append(states[i].returns, returns[i])
			if states[i].equity > states[i].peak {
				states[i].peak = states[i].equity
			}
			dd := states[i].peak - states[i].equity
			if dd > states[i].maxDD {
				states[i].maxDD = dd
			}
			drawdowns[i] = -dd
		}

		ts := now.Add(time.Duration(step-horizon+1) * time.Minute)
		points = append(points, quantResearchPoint{
			Step:                         step + 1,
			TS:                           ts.Format(time.RFC3339Nano),
			Label:                        ts.Format("15:04"),
			SourceID:                     s.source.ID,
			SourceLabel:                  s.source.Label,
			Regime:                       s.regime,
			Mid:                          price,
			ReturnBps:                    returnBps,
			RealizedVolBps:               realizedVol,
			SpreadBps:                    spread,
			Imbalance:                    micro.Imbalance + 0.18*math.Sin(float64(step)/13+float64(seed%29)),
			LiquidityScore:               liquidity,
			ToxicityScore:                toxicity,
			CallbackBps:                  callbackBps,
			DrawdownBps:                  -callbackBps,
			TWAPBps:                      states[0].equity,
			VWAPBps:                      states[1].equity,
			AvellanedaStoikovBps:         states[2].equity,
			RLCallbackGuardBps:           states[3].equity,
			TWAPDrawdownBps:              drawdowns[0],
			VWAPDrawdownBps:              drawdowns[1],
			AvellanedaStoikovDrawdownBps: drawdowns[2],
			RLCallbackGuardDrawdownBps:   drawdowns[3],
		})
	}

	events := detectCallbackEvents(s, points, 8.0)
	strategies := make([]quantResearchStrategy, 0, len(states))
	for _, state := range states {
		capture := 0.0
		if state.name == "RL callback guard" {
			capture = callbackCapture
		}
		strategies = append(strategies, summarizeStrategy(s, state, len(events), capture))
	}
	if len(events) == 0 && maxCallbackForSource > 0 {
		events = append(events, quantCallbackEvent{
			SourceID:      s.source.ID,
			SourceLabel:   s.source.Label,
			Regime:        s.regime,
			StartStep:     1,
			TroughStep:    horizon,
			RecoveryStep:  -1,
			DurationSteps: horizon,
			DepthBps:      maxCallbackForSource,
			RecoveryBps:   0,
			Action:        callbackAction(maxCallbackForSource, 0),
		})
	}
	return points, strategies, events
}

func deterministicWave(step, seed, vol float64) float64 {
	return vol * (0.70*math.Sin(step/5.7+seed*0.013) + 0.45*math.Cos(step/11.3+seed*0.021) + 0.25*math.Sin(step/2.9+seed*0.031))
}

func detectCallbackEvents(s researchScenario, points []quantResearchPoint, threshold float64) []quantCallbackEvent {
	events := []quantCallbackEvent{}
	active := false
	start := 0
	trough := 0
	depth := 0.0
	for i, point := range points {
		if !active && point.CallbackBps >= threshold {
			active = true
			start = i
			trough = i
			depth = point.CallbackBps
			continue
		}
		if active && point.CallbackBps > depth {
			trough = i
			depth = point.CallbackBps
		}
		if active && (point.CallbackBps < threshold*0.25 || i == len(points)-1) {
			recovery := i
			if i == len(points)-1 && point.CallbackBps >= threshold*0.25 {
				recovery = -1
			}
			recoveryBps := 0.0
			if recovery >= 0 {
				recoveryBps = math.Max(0, depth-point.CallbackBps)
			}
			troughPoint := points[trough]
			events = append(events, quantCallbackEvent{
				SourceID:         s.source.ID,
				SourceLabel:      s.source.Label,
				Regime:           s.regime,
				StartStep:        points[start].Step,
				TroughStep:       troughPoint.Step,
				RecoveryStep:     recoveryStep(points, recovery),
				DurationSteps:    points[i].Step - points[start].Step + 1,
				DepthBps:         depth,
				RecoveryBps:      recoveryBps,
				SpreadAtTrough:   troughPoint.SpreadBps,
				ToxicityAtTrough: troughPoint.ToxicityScore,
				Action:           callbackAction(depth, troughPoint.ToxicityScore),
			})
			active = false
			if len(events) >= 4 {
				return events
			}
		}
	}
	return events
}

func recoveryStep(points []quantResearchPoint, idx int) int {
	if idx < 0 || idx >= len(points) {
		return -1
	}
	return points[idx].Step
}

func callbackAction(depthBps, toxicity float64) string {
	switch {
	case depthBps >= 25 || toxicity >= 0.75:
		return "cut participation, switch to callback guard, require liquidity recovery"
	case depthBps >= 14:
		return "halve participation and use passive POV until spread normalizes"
	default:
		return "continue schedule with tighter drawdown budget"
	}
}

func summarizeStrategy(s researchScenario, state researchStrategyState, callbackEvents int, capture float64) quantResearchStrategy {
	sharpe, sortino, hitRate := returnStats(state.returns)
	calmar := 0.0
	if state.maxDD > 1e-9 {
		calmar = state.equity / state.maxDD
	}
	return quantResearchStrategy{
		SourceID:           s.source.ID,
		SourceLabel:        s.source.Label,
		Name:               state.name,
		Family:             state.family,
		LastBps:            state.equity,
		PnlBps:             state.equity,
		MaxDrawdownBps:     state.maxDD,
		Sharpe:             sharpe,
		Sortino:            sortino,
		Calmar:             calmar,
		HitRate:            hitRate,
		Turnover:           state.turnover,
		CallbackCaptureBps: capture,
		CallbackEvents:     callbackEvents,
	}
}

func returnStats(values []float64) (sharpe float64, sortino float64, hitRate float64) {
	if len(values) == 0 {
		return 0, 0, 0
	}
	avg := mean(values)
	sd := stddev(values)
	downside := make([]float64, 0, len(values))
	wins := 0
	for _, value := range values {
		if value > 0 {
			wins++
		}
		if value < 0 {
			downside = append(downside, value)
		}
	}
	if sd > 1e-9 {
		sharpe = (avg / sd) * math.Sqrt(float64(len(values)))
	}
	downsideDev := stddev(downside)
	if downsideDev > 1e-9 {
		sortino = (avg / downsideDev) * math.Sqrt(float64(len(values)))
	}
	return sharpe, sortino, float64(wins) / float64(len(values))
}

func summarizeResearch(strategies []quantResearchStrategy, events []quantCallbackEvent) quantResearchSummary {
	summary := quantResearchSummary{CallbackEvents: len(events)}
	seenSources := map[string]struct{}{}
	for _, event := range events {
		if event.DepthBps > summary.MaxCallbackBps {
			summary.MaxCallbackBps = event.DepthBps
			summary.WorstSourceID = event.SourceID
			summary.WorstSourceLabel = event.SourceLabel
		}
		seenSources[event.SourceID] = struct{}{}
	}
	bestSet := false
	for _, strategy := range strategies {
		seenSources[strategy.SourceID] = struct{}{}
		if !bestSet || strategy.PnlBps > summary.BestStrategyPnlBps {
			bestSet = true
			summary.BestStrategy = strategy.Name
			summary.BestStrategyPnlBps = strategy.PnlBps
		}
		if strategy.Name == "RL callback guard" {
			if summary.RLGuardDrawdownBps == 0 || strategy.MaxDrawdownBps > summary.RLGuardDrawdownBps {
				summary.RLGuardDrawdownBps = strategy.MaxDrawdownBps
			}
		}
	}
	summary.DataSourceCount = len(seenSources)
	return summary
}

func parseResearchSeed(raw string, now time.Time) int64 {
	if raw == "" {
		return now.Unix() / 60
	}
	seed, err := strconv.ParseInt(raw, 10, 64)
	if err != nil {
		return now.Unix() / 60
	}
	return seed
}

func mean(values []float64) float64 {
	if len(values) == 0 {
		return 0
	}
	sum := 0.0
	for _, value := range values {
		sum += value
	}
	return sum / float64(len(values))
}

func stddev(values []float64) float64 {
	if len(values) < 2 {
		return 0
	}
	avg := mean(values)
	var sum float64
	for _, value := range values {
		diff := value - avg
		sum += diff * diff
	}
	return math.Sqrt(sum / float64(len(values)-1))
}

func clampFloat(value, minValue, maxValue float64) float64 {
	return math.Min(math.Max(value, minValue), maxValue)
}

func stringsTitle(value string) string {
	if value == "" {
		return value
	}
	return strings.ToUpper(value[:1]) + value[1:]
}
