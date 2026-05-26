package api

import "testing"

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
