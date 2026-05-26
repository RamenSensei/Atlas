package api

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"net/url"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

const coinbaseExchangeAPI = "https://api.exchange.coinbase.com"

type universeCandle struct {
	TS     time.Time
	Open   float64
	High   float64
	Low    float64
	Close  float64
	Volume float64
}

type quantUniverseAsset struct {
	Symbol         string  `json:"symbol"`
	Venue          string  `json:"venue"`
	DataSource     string  `json:"data_source"`
	Price          float64 `json:"price"`
	Return1HBps    float64 `json:"return_1h_bps"`
	Return24HBps   float64 `json:"return_24h_bps"`
	RealizedVolBps float64 `json:"realized_vol_bps"`
	BetaToBTC      float64 `json:"beta_to_btc"`
	CorrToBTC      float64 `json:"corr_to_btc"`
	MomentumZ      float64 `json:"momentum_z"`
	LiquidityScore float64 `json:"liquidity_score"`
	CallbackBps    float64 `json:"callback_bps"`
	MaxDrawdownBps float64 `json:"max_drawdown_bps"`
	SignalScore    float64 `json:"signal_score"`
	CurrentWeight  float64 `json:"current_weight"`
	TargetWeight   float64 `json:"target_weight"`
	DeltaWeight    float64 `json:"delta_weight"`
	Action         string  `json:"action"`
	Reason         string  `json:"reason"`
}

type quantFactorExposure struct {
	Factor      string  `json:"factor"`
	Exposure    float64 `json:"exposure"`
	Limit       float64 `json:"limit"`
	Utilization float64 `json:"utilization"`
	Action      string  `json:"action"`
}

type quantRiskBudget struct {
	GrossExposure        float64 `json:"gross_exposure"`
	NetExposure          float64 `json:"net_exposure"`
	RiskMode             string  `json:"risk_mode"`
	ExpectedShortfallBps float64 `json:"expected_shortfall_bps"`
	PortfolioVolBps      float64 `json:"portfolio_vol_bps"`
	CallbackAtRiskBps    float64 `json:"callback_at_risk_bps"`
	MaxDrawdownBps       float64 `json:"max_drawdown_bps"`
	CashWeight           float64 `json:"cash_weight"`
}

type quantRebalanceTicket struct {
	Seq          int      `json:"seq"`
	Symbol       string   `json:"symbol"`
	Side         string   `json:"side"`
	TargetWeight float64  `json:"target_weight"`
	DeltaWeight  float64  `json:"delta_weight"`
	NotionalPct  float64  `json:"notional_pct"`
	Urgency      string   `json:"urgency"`
	OrderType    string   `json:"order_type"`
	Reason       string   `json:"reason"`
	RiskFlags    []string `json:"risk_flags"`
}

type quantUniverseResponse struct {
	TS                string                 `json:"ts"`
	Symbols           []string               `json:"symbols"`
	Venue             string                 `json:"venue"`
	Granularity       int                    `json:"granularity"`
	DataSource        string                 `json:"data_source"`
	Assets            []quantUniverseAsset   `json:"assets"`
	FactorExposures   []quantFactorExposure  `json:"factor_exposures"`
	RiskBudget        quantRiskBudget        `json:"risk_budget"`
	RebalanceTickets  []quantRebalanceTicket `json:"rebalance_tickets"`
	CorrelationMatrix [][]float64            `json:"correlation_matrix"`
}

type symbolProfile struct {
	Symbol        string
	BasePrice     float64
	Beta          float64
	VolScale      float64
	LiquidityBase float64
	CurrentWeight float64
}

// QuantUniverseHandler returns a multi-asset quant operations universe.
func (h *Handlers) QuantUniverseHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}
	symbols, err := parseQuantUniverseSymbols(r.URL.Query().Get("symbols"))
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	granularity := parseBoundedInt(r.URL.Query().Get("granularity"), 300, 60, 3600)
	if granularity != 60 && granularity != 300 && granularity != 900 && granularity != 3600 {
		granularity = 300
	}

	ctx, cancel := withTimeout(r.Context(), 4*time.Second)
	defer cancel()
	out := buildQuantUniverse(ctx, symbols, granularity, time.Now().UTC())
	_ = json.NewEncoder(w).Encode(out)
}

func parseQuantUniverseSymbols(raw string) ([]string, error) {
	if strings.TrimSpace(raw) == "" {
		return append([]string(nil), quantSupportedSymbols[:5]...), nil
	}
	parts := strings.Split(raw, ",")
	out := make([]string, 0, len(parts))
	seen := map[string]struct{}{}
	for _, part := range parts {
		symbol := normalizeSymbol(part)
		if symbol == "" {
			continue
		}
		if !isSupportedQuantSymbol(symbol) {
			return nil, fmt.Errorf("unsupported quant symbol: %s", symbol)
		}
		if _, ok := seen[symbol]; ok {
			continue
		}
		seen[symbol] = struct{}{}
		out = append(out, symbol)
	}
	if len(out) == 0 {
		return nil, fmt.Errorf("symbols must contain at least one supported product")
	}
	if len(out) > 8 {
		return nil, fmt.Errorf("symbols supports at most 8 products")
	}
	return out, nil
}

func buildQuantUniverse(ctx context.Context, symbols []string, granularity int, now time.Time) quantUniverseResponse {
	candles := loadUniverseCandles(ctx, symbols, granularity, now)
	returns := map[string][]float64{}
	for _, symbol := range symbols {
		returns[symbol] = candleReturns(candles[symbol])
	}
	btcReturns := returns[defaultSymbol]
	if len(btcReturns) == 0 && len(symbols) > 0 {
		btcReturns = returns[symbols[0]]
	}

	currentTotal := 0.0
	for _, symbol := range symbols {
		currentTotal += profileForSymbol(symbol).CurrentWeight
	}
	if currentTotal <= 0 {
		currentTotal = 1
	}

	assets := make([]quantUniverseAsset, 0, len(symbols))
	rawTarget := make([]float64, 0, len(symbols))
	for _, symbol := range symbols {
		profile := profileForSymbol(symbol)
		c := candles[symbol]
		r := returns[symbol]
		source := "derived_fallback"
		if len(c) > 0 && !sameMinute(c[0].TS, fallbackStart(now, granularity, len(c))) {
			source = "coinbase_exchange_rest"
		}
		asset := summarizeUniverseAsset(symbol, profile, c, r, btcReturns, source)
		asset.CurrentWeight = profile.CurrentWeight / currentTotal
		raw := math.Max(0.005, (1/math.Max(asset.RealizedVolBps, 1))*math.Max(0.15, 1+asset.SignalScore/2.8)*math.Max(0.20, asset.LiquidityScore/100)*math.Max(0.25, 1-asset.CallbackBps/500))
		rawTarget = append(rawTarget, raw)
		assets = append(assets, asset)
	}
	targetTotal := 0.0
	for _, raw := range rawTarget {
		targetTotal += raw
	}
	if targetTotal <= 0 {
		targetTotal = 1
	}
	for i := range assets {
		assets[i].TargetWeight = rawTarget[i] / targetTotal
		assets[i].DeltaWeight = assets[i].TargetWeight - assets[i].CurrentWeight
		assets[i].Action, assets[i].Reason = universeAction(assets[i])
	}

	sort.SliceStable(assets, func(i, j int) bool {
		return assets[i].TargetWeight > assets[j].TargetWeight
	})

	return quantUniverseResponse{
		TS:                now.Format(time.RFC3339Nano),
		Symbols:           symbols,
		Venue:             "coinbase",
		Granularity:       granularity,
		DataSource:        universeDataSource(assets),
		Assets:            assets,
		FactorExposures:   universeFactorExposures(assets),
		RiskBudget:        universeRiskBudget(assets),
		RebalanceTickets:  universeTickets(assets),
		CorrelationMatrix: universeCorrelationMatrix(symbols, returns),
	}
}

func loadUniverseCandles(ctx context.Context, symbols []string, granularity int, now time.Time) map[string][]universeCandle {
	type result struct {
		symbol  string
		candles []universeCandle
		ok      bool
	}
	ch := make(chan result, len(symbols))
	var wg sync.WaitGroup
	for _, symbol := range symbols {
		wg.Add(1)
		go func(symbol string) {
			defer wg.Done()
			c, ok := fetchCoinbaseCandles(ctx, symbol, granularity)
			if !ok {
				c = fallbackCandles(symbol, now, 288, granularity)
			}
			ch <- result{symbol: symbol, candles: c, ok: ok}
		}(symbol)
	}
	wg.Wait()
	close(ch)

	out := make(map[string][]universeCandle, len(symbols))
	for item := range ch {
		out[item.symbol] = item.candles
	}
	return out
}

func fetchCoinbaseCandles(ctx context.Context, symbol string, granularity int) ([]universeCandle, bool) {
	u := fmt.Sprintf("%s/products/%s/candles?granularity=%d", coinbaseExchangeAPI, url.PathEscape(symbol), granularity)
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, u, nil)
	if err != nil {
		return nil, false
	}
	req.Header.Set("User-Agent", "atlas-mars-quant-universe/0.1")
	res, err := (&http.Client{Timeout: 3 * time.Second}).Do(req)
	if err != nil {
		return nil, false
	}
	defer res.Body.Close()
	if res.StatusCode >= 400 {
		return nil, false
	}
	var raw [][]any
	if err := json.NewDecoder(res.Body).Decode(&raw); err != nil {
		return nil, false
	}
	out := make([]universeCandle, 0, len(raw))
	for _, row := range raw {
		if len(row) < 5 {
			continue
		}
		ts, ok1 := floatFromAny(row[0])
		low, ok2 := floatFromAny(row[1])
		high, ok3 := floatFromAny(row[2])
		open, ok4 := floatFromAny(row[3])
		closePrice, ok5 := floatFromAny(row[4])
		volume := 0.0
		if len(row) > 5 {
			volume, _ = floatFromAny(row[5])
		}
		if !(ok1 && ok2 && ok3 && ok4 && ok5) || closePrice <= 0 {
			continue
		}
		out = append(out, universeCandle{
			TS:     time.Unix(int64(ts), 0).UTC(),
			Open:   open,
			High:   high,
			Low:    low,
			Close:  closePrice,
			Volume: volume,
		})
	}
	sort.Slice(out, func(i, j int) bool { return out[i].TS.Before(out[j].TS) })
	if len(out) < 24 {
		return nil, false
	}
	return out, true
}

func floatFromAny(value any) (float64, bool) {
	switch v := value.(type) {
	case float64:
		return v, isFinite(v)
	case string:
		parsed, err := strconv.ParseFloat(v, 64)
		return parsed, err == nil && isFinite(parsed)
	default:
		return 0, false
	}
}

func fallbackCandles(symbol string, now time.Time, n int, granularity int) []universeCandle {
	profile := profileForSymbol(symbol)
	out := make([]universeCandle, 0, n)
	start := fallbackStart(now, granularity, n)
	price := profile.BasePrice * (1 + 0.002*math.Sin(float64(now.Unix()/int64(max(granularity, 1)))))
	for i := 0; i < n; i++ {
		step := float64(i)
		retBps := profile.Beta*(0.7*math.Sin(step/19)+0.4*math.Cos(step/31)) + profile.VolScale*(0.5*math.Sin(step/7+profile.Beta))
		price *= 1 + retBps/10_000
		high := price * (1 + math.Abs(retBps)/20_000)
		low := price * (1 - math.Abs(retBps)/20_000)
		out = append(out, universeCandle{
			TS:     start.Add(time.Duration(i*granularity) * time.Second),
			Open:   price / (1 + retBps/10_000),
			High:   math.Max(high, price),
			Low:    math.Min(low, price),
			Close:  price,
			Volume: profile.LiquidityBase * 1000 * (1 + 0.2*math.Sin(step/13)),
		})
	}
	return out
}

func fallbackStart(now time.Time, granularity int, n int) time.Time {
	return now.Add(-time.Duration(n-1) * time.Duration(granularity) * time.Second).Truncate(time.Second)
}

func sameMinute(a, b time.Time) bool {
	return a.Truncate(time.Minute).Equal(b.Truncate(time.Minute))
}

func profileForSymbol(symbol string) symbolProfile {
	switch normalizeSymbol(symbol) {
	case "ETH-USD":
		return symbolProfile{Symbol: "ETH-USD", BasePrice: 3900, Beta: 1.24, VolScale: 1.05, LiquidityBase: 88, CurrentWeight: 0.24}
	case "SOL-USD":
		return symbolProfile{Symbol: "SOL-USD", BasePrice: 175, Beta: 1.72, VolScale: 1.45, LiquidityBase: 73, CurrentWeight: 0.14}
	case "XRP-USD":
		return symbolProfile{Symbol: "XRP-USD", BasePrice: 2.3, Beta: 1.08, VolScale: 1.18, LiquidityBase: 68, CurrentWeight: 0.10}
	case "DOGE-USD":
		return symbolProfile{Symbol: "DOGE-USD", BasePrice: 0.22, Beta: 1.96, VolScale: 1.75, LiquidityBase: 58, CurrentWeight: 0.07}
	case "LINK-USD":
		return symbolProfile{Symbol: "LINK-USD", BasePrice: 18, Beta: 1.38, VolScale: 1.28, LiquidityBase: 64, CurrentWeight: 0.06}
	default:
		return symbolProfile{Symbol: defaultSymbol, BasePrice: 78_000, Beta: 1.0, VolScale: 0.82, LiquidityBase: 96, CurrentWeight: 0.39}
	}
}

func summarizeUniverseAsset(symbol string, profile symbolProfile, candles []universeCandle, returns []float64, btcReturns []float64, dataSource string) quantUniverseAsset {
	last := candles[len(candles)-1]
	price := last.Close
	ret1h := candleReturnBps(candles, 12)
	ret24h := candleReturnBps(candles, min(288, len(candles)-1))
	vol := stddev(returns) * math.Sqrt(288)
	beta, corr := betaAndCorr(returns, btcReturns)
	if symbol == defaultSymbol {
		beta, corr = 1, 1
	}
	momentum := momentumZ(returns, 24)
	drawdown, callback := candleDrawdown(candles)
	volumeScore := liquidityScore(profile, candles)
	signal := clampFloat(0.45*momentum+0.22*(ret1h/50)+0.20*((volumeScore-50)/50)-0.28*(callback/80)-0.16*(vol/120), -3, 3)
	return quantUniverseAsset{
		Symbol:         symbol,
		Venue:          "coinbase",
		DataSource:     dataSource,
		Price:          price,
		Return1HBps:    ret1h,
		Return24HBps:   ret24h,
		RealizedVolBps: vol,
		BetaToBTC:      beta,
		CorrToBTC:      corr,
		MomentumZ:      momentum,
		LiquidityScore: volumeScore,
		CallbackBps:    callback,
		MaxDrawdownBps: drawdown,
		SignalScore:    signal,
	}
}

func candleReturns(candles []universeCandle) []float64 {
	out := make([]float64, 0, max(0, len(candles)-1))
	for i := 1; i < len(candles); i++ {
		prev := candles[i-1].Close
		next := candles[i].Close
		if prev > 0 && next > 0 {
			out = append(out, math.Log(next/prev)*10_000)
		}
	}
	return out
}

func candleReturnBps(candles []universeCandle, lookback int) float64 {
	if len(candles) < 2 {
		return 0
	}
	end := len(candles) - 1
	start := max(0, end-lookback)
	if candles[start].Close <= 0 {
		return 0
	}
	return math.Log(candles[end].Close/candles[start].Close) * 10_000
}

func momentumZ(returns []float64, lookback int) float64 {
	if len(returns) == 0 {
		return 0
	}
	start := max(0, len(returns)-lookback)
	window := returns[start:]
	sd := stddev(window)
	if sd <= 1e-9 {
		return 0
	}
	return mean(window) / sd
}

func candleDrawdown(candles []universeCandle) (maxDrawdown float64, callback float64) {
	peak := 0.0
	for _, candle := range candles {
		if candle.Close > peak {
			peak = candle.Close
		}
		if peak > 0 {
			dd := safeBps(peak-candle.Close, peak)
			if dd > maxDrawdown {
				maxDrawdown = dd
			}
		}
	}
	if len(candles) > 0 && peak > 0 {
		callback = safeBps(peak-candles[len(candles)-1].Close, peak)
	}
	return maxDrawdown, callback
}

func liquidityScore(profile symbolProfile, candles []universeCandle) float64 {
	if len(candles) == 0 {
		return profile.LiquidityBase
	}
	start := max(0, len(candles)-24)
	avgVol := 0.0
	for _, candle := range candles[start:] {
		avgVol += candle.Volume
	}
	avgVol /= float64(len(candles[start:]))
	volumeBoost := math.Log1p(math.Max(0, avgVol)) / 4
	return clampFloat(profile.LiquidityBase+volumeBoost, 0, 100)
}

func betaAndCorr(a []float64, b []float64) (float64, float64) {
	n := min(len(a), len(b))
	if n < 3 {
		return 1, 0
	}
	a = a[len(a)-n:]
	b = b[len(b)-n:]
	ma, mb := mean(a), mean(b)
	var cov, va, vb float64
	for i := 0; i < n; i++ {
		da := a[i] - ma
		db := b[i] - mb
		cov += da * db
		va += da * da
		vb += db * db
	}
	if va <= 1e-9 || vb <= 1e-9 {
		return 1, 0
	}
	return cov / vb, cov / math.Sqrt(va*vb)
}

func universeAction(asset quantUniverseAsset) (string, string) {
	switch {
	case asset.CallbackBps > 120 || asset.SignalScore < -0.85:
		return "reduce", "callback or negative signal exceeds risk budget"
	case asset.DeltaWeight > 0.025:
		return "add", "target weight above current after risk-parity optimizer"
	case asset.DeltaWeight < -0.025:
		return "trim", "target weight below current after drawdown adjustment"
	case asset.CorrToBTC > 0.92 && asset.BetaToBTC > 1.4:
		return "hedge", "high beta and high BTC correlation"
	default:
		return "hold", "inside rebalance band"
	}
}

func universeDataSource(assets []quantUniverseAsset) string {
	for _, asset := range assets {
		if asset.DataSource == "coinbase_exchange_rest" {
			return "coinbase_exchange_rest"
		}
	}
	return "derived_fallback"
}

func universeFactorExposures(assets []quantUniverseAsset) []quantFactorExposure {
	var beta, momentum, liquidity, callback float64
	for _, asset := range assets {
		beta += asset.TargetWeight * asset.BetaToBTC
		momentum += asset.TargetWeight * asset.MomentumZ
		liquidity += asset.TargetWeight * asset.LiquidityScore
		callback += asset.TargetWeight * asset.CallbackBps
	}
	return []quantFactorExposure{
		factorExposure("BTC beta", beta, 1.25, "hedge beta with BTC perpetual or reduce high-beta alts"),
		factorExposure("Momentum", momentum, 0.85, "rebalance toward positive momentum names"),
		factorExposure("Liquidity", liquidity, 75, "route large tickets to high-liquidity windows"),
		factorExposure("Callback at risk", callback, 80, "tighten callback guard and lower POV caps"),
	}
}

func factorExposure(name string, exposure float64, limit float64, action string) quantFactorExposure {
	util := 0.0
	if limit != 0 {
		util = math.Abs(exposure / limit)
	}
	if name == "Liquidity" && limit != 0 {
		util = math.Abs(limit / math.Max(exposure, 1e-9))
	}
	return quantFactorExposure{Factor: name, Exposure: exposure, Limit: limit, Utilization: util, Action: action}
}

func universeRiskBudget(assets []quantUniverseAsset) quantRiskBudget {
	var gross, net, vol, es, callback, dd float64
	for _, asset := range assets {
		absW := math.Abs(asset.TargetWeight)
		gross += absW
		net += asset.TargetWeight
		vol += absW * asset.RealizedVolBps
		es += absW * (asset.RealizedVolBps*1.65 + asset.CallbackBps*0.35)
		callback += absW * asset.CallbackBps
		dd = math.Max(dd, asset.MaxDrawdownBps)
	}
	riskMode := "normal"
	if callback > 80 || es > 260 {
		riskMode = "callback_guard"
	} else if vol > 180 {
		riskMode = "volatility_cut"
	}
	return quantRiskBudget{
		GrossExposure:        gross,
		NetExposure:          net,
		RiskMode:             riskMode,
		ExpectedShortfallBps: es,
		PortfolioVolBps:      vol,
		CallbackAtRiskBps:    callback,
		MaxDrawdownBps:       dd,
		CashWeight:           math.Max(0, 1-gross),
	}
}

func universeTickets(assets []quantUniverseAsset) []quantRebalanceTicket {
	tickets := []quantRebalanceTicket{}
	for _, asset := range assets {
		if math.Abs(asset.DeltaWeight) < 0.015 && asset.Action == "hold" {
			continue
		}
		side := "buy"
		if asset.DeltaWeight < 0 || asset.Action == "reduce" || asset.Action == "trim" {
			side = "sell"
		}
		flags := []string{}
		if asset.CallbackBps > 100 {
			flags = append(flags, "callback_budget")
		}
		if asset.LiquidityScore < 65 {
			flags = append(flags, "thin_liquidity")
		}
		if asset.BetaToBTC > 1.5 {
			flags = append(flags, "high_beta")
		}
		urgency := "balanced"
		orderType := "pov"
		if asset.CallbackBps > 120 || asset.SignalScore < -1 {
			urgency = "urgent"
			orderType = "reduce-only twap"
		} else if asset.LiquidityScore > 85 {
			orderType = "vwap"
		}
		tickets = append(tickets, quantRebalanceTicket{
			Seq:          len(tickets) + 1,
			Symbol:       asset.Symbol,
			Side:         side,
			TargetWeight: asset.TargetWeight,
			DeltaWeight:  asset.DeltaWeight,
			NotionalPct:  math.Abs(asset.DeltaWeight) * 100,
			Urgency:      urgency,
			OrderType:    orderType,
			Reason:       asset.Reason,
			RiskFlags:    flags,
		})
	}
	return tickets
}

func universeCorrelationMatrix(symbols []string, returns map[string][]float64) [][]float64 {
	matrix := make([][]float64, len(symbols))
	for i, left := range symbols {
		matrix[i] = make([]float64, len(symbols))
		for j, right := range symbols {
			if i == j {
				matrix[i][j] = 1
				continue
			}
			_, corr := betaAndCorr(returns[left], returns[right])
			matrix[i][j] = corr
		}
	}
	return matrix
}
