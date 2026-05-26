package api

import (
	"context"
	"testing"
	"time"
)

func TestComputeMicrostructure(t *testing.T) {
	bids := []quantLevel{
		{Price: 99, Qty: 2},
		{Price: 98, Qty: 3},
	}
	asks := []quantLevel{
		{Price: 101, Qty: 1},
		{Price: 102, Qty: 4},
	}

	got, err := computeMicrostructure("BTC-USD", "now", bids, asks, 2, 3)
	if err != nil {
		t.Fatalf("computeMicrostructure returned error: %v", err)
	}
	if got.Mid != 100 {
		t.Fatalf("mid = %v, want 100", got.Mid)
	}
	if got.SpreadBps != 200 {
		t.Fatalf("spread bps = %v, want 200", got.SpreadBps)
	}
	if got.BidDepth != 5 || got.AskDepth != 5 {
		t.Fatalf("depth = %v/%v, want 5/5", got.BidDepth, got.AskDepth)
	}
	if got.BuySweep.VWAP != 101.66666666666667 {
		t.Fatalf("buy vwap = %v", got.BuySweep.VWAP)
	}
}

func TestBuildExecutionPlanFlagsParticipation(t *testing.T) {
	micro := microstructureResponse{
		Symbol:    "BTC-USD",
		BestBid:   99,
		BestAsk:   101,
		Mid:       100,
		AskDepth:  2,
		BidDepth:  2,
		BuySweep:  sweepEstimate{Side: "buy", Qty: 10, FilledQty: 2, VWAP: 101, SlippageBps: 100, Complete: false},
		SellSweep: sweepEstimate{Side: "sell", Qty: 10, FilledQty: 2, VWAP: 99, SlippageBps: 100, Complete: false},
	}
	req := executionPlanRequest{
		Symbol:              "BTC-USD",
		Side:                "buy",
		HorizonMinutes:      10,
		Slices:              5,
		MaxParticipationPct: 10,
		Urgency:             "urgent",
	}

	got := buildExecutionPlan(req, 10, micro)
	if len(got.Schedule) != 5 {
		t.Fatalf("schedule length = %d, want 5", len(got.Schedule))
	}
	if got.Schedule[0].LimitPrice != 101 {
		t.Fatalf("urgent buy limit = %v, want 101", got.Schedule[0].LimitPrice)
	}
	if len(got.RiskFlags) != 3 {
		t.Fatalf("risk flags = %#v, want 3 flags", got.RiskFlags)
	}
}

func TestBuildQuantResearchProducesDynamicCallbackCurves(t *testing.T) {
	micro := microstructureResponse{
		Symbol:    "BTC-USD",
		BestBid:   99.99,
		BestAsk:   100.01,
		Mid:       100,
		SpreadBps: 2,
		BidDepth:  8,
		AskDepth:  6,
		Imbalance: 0.25,
		BuySweep:  sweepEstimate{Side: "buy", Qty: 1, FilledQty: 1, VWAP: 100.02, Complete: true},
		SellSweep: sweepEstimate{Side: "sell", Qty: 1, FilledQty: 1, VWAP: 99.98, Complete: true},
	}
	metrics := metricsSummaryResponse{
		Source:                "live",
		MarketDataSource:      "coinbase",
		MarketDataVenue:       "coinbase",
		MarketDataSymbol:      "BTC-USD",
		MarketDataConnected:   true,
		MarketDataEventsTotal: 1000,
	}

	got := buildQuantResearch("BTC-USD", micro, metrics, 120, 7, time.Date(2026, 5, 26, 12, 0, 0, 0, time.UTC))
	if len(got.Sources) < 4 {
		t.Fatalf("sources = %d, want at least 4", len(got.Sources))
	}
	if len(got.Points) != got.HorizonSteps*len(got.Sources) {
		t.Fatalf("points = %d, want %d", len(got.Points), got.HorizonSteps*len(got.Sources))
	}
	if len(got.CallbackEvents) == 0 {
		t.Fatalf("expected callback events")
	}
	if got.Summary.MaxCallbackBps <= 0 || got.Summary.DataSourceCount < 4 {
		t.Fatalf("bad summary: %+v", got.Summary)
	}
	var twapDD, rlDD float64
	for _, strategy := range got.Strategies {
		if strategy.SourceID != "replay_liquidity_gap" {
			continue
		}
		switch strategy.Name {
		case "TWAP":
			twapDD = strategy.MaxDrawdownBps
		case "RL callback guard":
			rlDD = strategy.MaxDrawdownBps
		}
	}
	if twapDD <= 0 || rlDD <= 0 {
		t.Fatalf("expected strategy drawdowns, twap=%v rl=%v", twapDD, rlDD)
	}
	if rlDD > twapDD {
		t.Fatalf("RL callback guard drawdown = %v, want <= TWAP %v", rlDD, twapDD)
	}
}

func TestParseQuantUniverseSymbols(t *testing.T) {
	got, err := parseQuantUniverseSymbols("eth-usd,BTC-USD,eth-usd,SOL-USD")
	if err != nil {
		t.Fatalf("parseQuantUniverseSymbols returned error: %v", err)
	}
	want := []string{"ETH-USD", "BTC-USD", "SOL-USD"}
	if len(got) != len(want) {
		t.Fatalf("symbols = %#v, want %#v", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("symbols = %#v, want %#v", got, want)
		}
	}
	if _, err := parseQuantUniverseSymbols("ETH-BTC"); err == nil {
		t.Fatalf("unsupported quant symbol was accepted")
	}
}

func TestBuildQuantUniverseFromFallbackCandles(t *testing.T) {
	now := time.Date(2026, 5, 26, 12, 0, 0, 0, time.UTC)
	out := buildQuantUniverse(contextWithImmediateCancel(), []string{"BTC-USD", "ETH-USD", "SOL-USD"}, 300, now)
	if len(out.Assets) != 3 {
		t.Fatalf("assets = %d, want 3", len(out.Assets))
	}
	if len(out.FactorExposures) < 4 {
		t.Fatalf("factor exposures = %d, want at least 4", len(out.FactorExposures))
	}
	if len(out.CorrelationMatrix) != 3 || len(out.CorrelationMatrix[0]) != 3 {
		t.Fatalf("bad correlation matrix shape: %#v", out.CorrelationMatrix)
	}
	if out.RiskBudget.GrossExposure <= 0 || out.RiskBudget.ExpectedShortfallBps <= 0 {
		t.Fatalf("bad risk budget: %+v", out.RiskBudget)
	}
}

func contextWithImmediateCancel() context.Context {
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	return ctx
}
