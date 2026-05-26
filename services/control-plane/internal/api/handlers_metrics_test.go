package api

import (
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

func TestHasAnyMetricAllowsZeroValuedLiveSeries(t *testing.T) {
	parsed := map[string]float64{"atlas_orders_placed_total": 0}

	if !hasAnyMetric(parsed, "atlas_orders_placed_total") {
		t.Fatal("expected zero-valued known metric to count as live")
	}
}
