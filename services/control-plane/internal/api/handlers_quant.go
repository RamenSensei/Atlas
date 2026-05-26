package api

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"strconv"
	"strings"
	"time"

	pb "github.com/atlas-mars/control-plane/internal/pb/atlas/v1"
)

type quantLevel struct {
	Price float64 `json:"price"`
	Qty   float64 `json:"qty"`
}

type sweepEstimate struct {
	Side        string  `json:"side"`
	Qty         float64 `json:"qty"`
	FilledQty   float64 `json:"filled_qty"`
	VWAP        float64 `json:"vwap"`
	SlippageBps float64 `json:"slippage_bps"`
	Complete    bool    `json:"complete"`
}

type microstructureResponse struct {
	Symbol       string        `json:"symbol"`
	TS           string        `json:"ts"`
	Depth        int           `json:"depth"`
	BestBid      float64       `json:"best_bid"`
	BestAsk      float64       `json:"best_ask"`
	Mid          float64       `json:"mid"`
	Microprice   float64       `json:"microprice"`
	Spread       float64       `json:"spread"`
	SpreadBps    float64       `json:"spread_bps"`
	BidDepth     float64       `json:"bid_depth"`
	AskDepth     float64       `json:"ask_depth"`
	Imbalance    float64       `json:"imbalance"`
	BidNotional  float64       `json:"bid_notional"`
	AskNotional  float64       `json:"ask_notional"`
	BuySweep     sweepEstimate `json:"buy_sweep"`
	SellSweep    sweepEstimate `json:"sell_sweep"`
	UsedBidDepth int           `json:"used_bid_depth"`
	UsedAskDepth int           `json:"used_ask_depth"`
}

type executionPlanRequest struct {
	Symbol              string       `json:"symbol"`
	Side                string       `json:"side"`
	Qty                 decimalInput `json:"qty"`
	HorizonMinutes      int          `json:"horizon_minutes"`
	Slices              int          `json:"slices"`
	MaxParticipationPct float64      `json:"max_participation_pct"`
	Urgency             string       `json:"urgency"`
}

type executionPlanChild struct {
	Seq          int     `json:"seq"`
	AfterSeconds int     `json:"after_seconds"`
	Qty          float64 `json:"qty"`
	LimitPrice   float64 `json:"limit_price"`
	Style        string  `json:"style"`
}

type executionPlanResponse struct {
	Symbol               string               `json:"symbol"`
	Side                 string               `json:"side"`
	Qty                  float64              `json:"qty"`
	HorizonMinutes       int                  `json:"horizon_minutes"`
	Slices               int                  `json:"slices"`
	Urgency              string               `json:"urgency"`
	BenchmarkMid         float64              `json:"benchmark_mid"`
	ExpectedVWAP         float64              `json:"expected_vwap"`
	ExpectedSlippageBps  float64              `json:"expected_slippage_bps"`
	PassiveLimitPrice    float64              `json:"passive_limit_price"`
	AggressiveLimitPrice float64              `json:"aggressive_limit_price"`
	ParticipationPct     float64              `json:"participation_pct"`
	DisplayDepthQty      float64              `json:"display_depth_qty"`
	RiskFlags            []string             `json:"risk_flags"`
	Schedule             []executionPlanChild `json:"schedule"`
}

// QuantMicrostructureHandler returns real-time L2-derived microstructure metrics.
func (h *Handlers) QuantMicrostructureHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	symbol := normalizeSymbol(r.URL.Query().Get("symbol"))
	if symbol == "" {
		symbol = defaultSymbol
	}
	if !isSupportedSymbol(symbol) {
		http.Error(w, fmt.Sprintf("unsupported symbol: %s", symbol), http.StatusBadRequest)
		return
	}
	depth := parseBoundedInt(r.URL.Query().Get("depth"), 50, 1, 200)
	qty := parsePositiveFloat(r.URL.Query().Get("qty"), 1)

	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	snap, err := h.fetchBookSnapshot(ctx, symbol, depth)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	out, err := computeMicrostructure(symbol, timestampToRFC3339(snap.Ts), pbLevels(snap.Bids), pbLevels(snap.Asks), depth, qty)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	_ = json.NewEncoder(w).Encode(out)
}

// QuantExecutionPlanHandler builds a deterministic execution schedule from live L2 depth.
func (h *Handlers) QuantExecutionPlanHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	var in executionPlanRequest
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		http.Error(w, fmt.Sprintf("bad json: %v", err), http.StatusBadRequest)
		return
	}
	symbol := normalizeSymbol(in.Symbol)
	if symbol == "" {
		symbol = defaultSymbol
	}
	if !isSupportedSymbol(symbol) {
		http.Error(w, fmt.Sprintf("unsupported symbol: %s", symbol), http.StatusBadRequest)
		return
	}
	side := strings.ToLower(strings.TrimSpace(in.Side))
	if side != "buy" && side != "sell" {
		http.Error(w, "bad side", http.StatusBadRequest)
		return
	}
	qty, err := strconv.ParseFloat(in.Qty.String(), 64)
	if err != nil || !isFinitePositive(qty) {
		http.Error(w, "qty must be positive", http.StatusBadRequest)
		return
	}
	in.Symbol = symbol
	in.Side = side
	in.HorizonMinutes = clampInt(in.HorizonMinutes, 1, 390, 15)
	in.Slices = clampInt(in.Slices, 1, 100, 10)
	if in.MaxParticipationPct <= 0 || !isFinite(in.MaxParticipationPct) {
		in.MaxParticipationPct = 10
	}
	in.MaxParticipationPct = math.Min(in.MaxParticipationPct, 100)
	in.Urgency = normalizeUrgency(in.Urgency)

	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	snap, err := h.fetchBookSnapshot(ctx, symbol, 100)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	micro, err := computeMicrostructure(symbol, timestampToRFC3339(snap.Ts), pbLevels(snap.Bids), pbLevels(snap.Asks), 50, qty)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	out := buildExecutionPlan(in, qty, micro)
	_ = json.NewEncoder(w).Encode(out)
}

func (h *Handlers) fetchBookSnapshot(ctx context.Context, symbol string, depth int) (*pb.BookSnapshot, error) {
	if h.GW == nil {
		return nil, fmt.Errorf("order-gateway unavailable")
	}
	stream, err := h.GW.Stub().SubscribeBook(ctx, &pb.SubscribeBookRequest{
		Symbol: &pb.Symbol{Value: symbol},
		Depth:  uint32(depth),
	})
	if err != nil {
		return nil, err
	}
	return stream.Recv()
}

func pbLevels(levels []*pb.Level) []quantLevel {
	out := make([]quantLevel, 0, len(levels))
	for _, lvl := range levels {
		out = append(out, quantLevel{
			Price: decimalToFloat(lvl.GetPrice().GetValue()),
			Qty:   decimalToFloat(lvl.GetQty().GetValue()),
		})
	}
	return out
}

func computeMicrostructure(symbol, ts string, bids, asks []quantLevel, depth int, sweepQty float64) (microstructureResponse, error) {
	if len(bids) == 0 || len(asks) == 0 {
		return microstructureResponse{}, fmt.Errorf("book must be two-sided")
	}
	depth = clampInt(depth, 1, 200, 50)
	sweepQty = math.Max(sweepQty, 0)
	usedBids := bids[:min(depth, len(bids))]
	usedAsks := asks[:min(depth, len(asks))]
	bestBid := bids[0]
	bestAsk := asks[0]
	mid := (bestBid.Price + bestAsk.Price) / 2
	topQty := bestBid.Qty + bestAsk.Qty
	microprice := mid
	if topQty > 0 {
		microprice = (bestAsk.Price*bestBid.Qty + bestBid.Price*bestAsk.Qty) / topQty
	}
	bidDepth, bidNotional := aggregateSide(usedBids)
	askDepth, askNotional := aggregateSide(usedAsks)
	totalDepth := bidDepth + askDepth
	imbalance := 0.0
	if totalDepth > 0 {
		imbalance = (bidDepth - askDepth) / totalDepth
	}

	return microstructureResponse{
		Symbol:       symbol,
		TS:           ts,
		Depth:        depth,
		BestBid:      bestBid.Price,
		BestAsk:      bestAsk.Price,
		Mid:          mid,
		Microprice:   microprice,
		Spread:       bestAsk.Price - bestBid.Price,
		SpreadBps:    safeBps(bestAsk.Price-bestBid.Price, mid),
		BidDepth:     bidDepth,
		AskDepth:     askDepth,
		Imbalance:    imbalance,
		BidNotional:  bidNotional,
		AskNotional:  askNotional,
		BuySweep:     estimateSweep("buy", sweepQty, asks, mid),
		SellSweep:    estimateSweep("sell", sweepQty, bids, mid),
		UsedBidDepth: len(usedBids),
		UsedAskDepth: len(usedAsks),
	}, nil
}

func aggregateSide(levels []quantLevel) (qty float64, notional float64) {
	for _, level := range levels {
		qty += level.Qty
		notional += level.Price * level.Qty
	}
	return qty, notional
}

func estimateSweep(side string, qty float64, levels []quantLevel, mid float64) sweepEstimate {
	if qty <= 0 || len(levels) == 0 {
		return sweepEstimate{Side: side, Qty: qty, VWAP: mid, Complete: qty <= 0}
	}
	remaining := qty
	notional := 0.0
	filled := 0.0
	for _, level := range levels {
		take := math.Min(remaining, level.Qty)
		if take <= 0 {
			continue
		}
		notional += take * level.Price
		filled += take
		remaining -= take
		if remaining <= 1e-12 {
			break
		}
	}
	vwap := mid
	if filled > 0 {
		vwap = notional / filled
	}
	slippage := 0.0
	if mid > 0 {
		if side == "buy" {
			slippage = ((vwap - mid) / mid) * 10_000
		} else {
			slippage = ((mid - vwap) / mid) * 10_000
		}
	}
	return sweepEstimate{
		Side:        side,
		Qty:         qty,
		FilledQty:   filled,
		VWAP:        vwap,
		SlippageBps: slippage,
		Complete:    filled+1e-12 >= qty,
	}
}

func buildExecutionPlan(in executionPlanRequest, qty float64, micro microstructureResponse) executionPlanResponse {
	sweep := micro.BuySweep
	displayDepth := micro.AskDepth
	passive := micro.BestBid
	aggressive := micro.BestAsk
	if in.Side == "sell" {
		sweep = micro.SellSweep
		displayDepth = micro.BidDepth
		passive = micro.BestAsk
		aggressive = micro.BestBid
	}
	participation := 0.0
	if displayDepth > 0 {
		participation = (qty / displayDepth) * 100
	}
	flags := executionRiskFlags(sweep, participation, in.MaxParticipationPct)
	schedule := make([]executionPlanChild, 0, in.Slices)
	interval := int(math.Round(float64(in.HorizonMinutes*60) / float64(in.Slices)))
	sliceQty := qty / float64(in.Slices)
	for i := 0; i < in.Slices; i++ {
		schedule = append(schedule, executionPlanChild{
			Seq:          i + 1,
			AfterSeconds: i * interval,
			Qty:          sliceQty,
			LimitPrice:   childLimitPrice(in.Side, in.Urgency, passive, micro.Mid, aggressive),
			Style:        childStyle(in.Urgency),
		})
	}
	return executionPlanResponse{
		Symbol:               in.Symbol,
		Side:                 in.Side,
		Qty:                  qty,
		HorizonMinutes:       in.HorizonMinutes,
		Slices:               in.Slices,
		Urgency:              in.Urgency,
		BenchmarkMid:         micro.Mid,
		ExpectedVWAP:         sweep.VWAP,
		ExpectedSlippageBps:  sweep.SlippageBps,
		PassiveLimitPrice:    passive,
		AggressiveLimitPrice: aggressive,
		ParticipationPct:     participation,
		DisplayDepthQty:      displayDepth,
		RiskFlags:            flags,
		Schedule:             schedule,
	}
}

func childLimitPrice(side, urgency string, passive, mid, aggressive float64) float64 {
	weight := map[string]float64{"passive": 0.0, "balanced": 0.5, "urgent": 1.0}[urgency]
	price := passive + (aggressive-passive)*weight
	if urgency == "balanced" {
		price = mid
	}
	if side == "buy" {
		return math.Ceil(price*100) / 100
	}
	return math.Floor(price*100) / 100
}

func childStyle(urgency string) string {
	switch urgency {
	case "passive":
		return "maker"
	case "urgent":
		return "taker"
	default:
		return "adaptive"
	}
}

func executionRiskFlags(sweep sweepEstimate, participation float64, maxParticipation float64) []string {
	flags := []string{}
	if !sweep.Complete {
		flags = append(flags, "insufficient_displayed_depth")
	}
	if sweep.SlippageBps > 10 {
		flags = append(flags, "high_slippage")
	}
	if participation > maxParticipation {
		flags = append(flags, "participation_limit")
	}
	return flags
}

func parseBoundedInt(raw string, fallback int, minValue int, maxValue int) int {
	if strings.TrimSpace(raw) == "" {
		return fallback
	}
	parsed, err := strconv.Atoi(raw)
	if err != nil {
		return fallback
	}
	return clampInt(parsed, minValue, maxValue, fallback)
}

func parsePositiveFloat(raw string, fallback float64) float64 {
	if strings.TrimSpace(raw) == "" {
		return fallback
	}
	parsed, err := strconv.ParseFloat(raw, 64)
	if err != nil || !isFinitePositive(parsed) {
		return fallback
	}
	return parsed
}

func clampInt(value, minValue, maxValue, fallback int) int {
	if value == 0 {
		value = fallback
	}
	return min(max(value, minValue), maxValue)
}

func normalizeUrgency(value string) string {
	switch strings.ToLower(strings.TrimSpace(value)) {
	case "passive", "balanced", "urgent":
		return strings.ToLower(strings.TrimSpace(value))
	default:
		return "balanced"
	}
}

func isFinitePositive(value float64) bool {
	return value > 0 && isFinite(value)
}

func isFinite(value float64) bool {
	return !math.IsNaN(value) && !math.IsInf(value, 0)
}

func safeBps(numerator float64, denominator float64) float64 {
	if denominator <= 0 {
		return 0
	}
	return (numerator / denominator) * 10_000
}
