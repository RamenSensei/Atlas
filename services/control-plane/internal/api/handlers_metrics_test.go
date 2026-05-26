package api

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestParsePrometheusKillSwitchUsesActiveActor(t *testing.T) {
	parsed := parsePrometheusBody(strings.NewReader(`
atlas_kill_switch_active{actor="previous"} 0
atlas_kill_switch_active{actor="operator"} 1
`))

	if got := parsed["atlas_kill_switch_active"]; got != 1 {
		t.Fatalf("kill switch metric = %v, want 1", got)
	}
}

func TestParsePrometheusSumsLabelledCounters(t *testing.T) {
	parsed := parsePrometheusBody(strings.NewReader(`
atlas_orders_placed_total{symbol="BTC-USD",side="buy"} 7
atlas_orders_placed_total{symbol="BTC-USD",side="sell"} 11
atlas_fills_total{symbol="BTC-USD"} 5
`))

	if got := parsed["atlas_orders_placed_total"]; got != 18 {
		t.Fatalf("orders total = %v, want 18", got)
	}
	if got := parsed["atlas_fills_total"]; got != 5 {
		t.Fatalf("fills total = %v, want 5", got)
	}
}

func TestTryLiveMetricsKeepsFreshGatewayLive(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "text/plain; version=0.0.4")
		_, _ = w.Write([]byte(`
# HELP atlas_process_start_time_seconds Process start time in seconds since epoch
# TYPE atlas_process_start_time_seconds gauge
atlas_process_start_time_seconds 1779788160.267997
`))
	}))
	defer srv.Close()

	h := &Handlers{MetricsURL: srv.URL}
	got, ok := h.tryLiveMetrics(context.Background())
	if !ok {
		t.Fatal("expected reachable fresh metrics endpoint to be live")
	}
	if got.Source != "live" {
		t.Fatalf("source = %q, want live", got.Source)
	}
	if got.OrdersTotal != 0 || got.FillsTotal != 0 || got.RejectsTotal != 0 {
		t.Fatalf("fresh metrics should return zero counters, got %+v", got)
	}
}
