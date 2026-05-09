// services/llm-gateway/internal/router_test.go
package gateway

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func TestTokenBucketAllow(t *testing.T) {
	tb := NewTokenBucket(5, 1.0)
	// The bucket starts full, so the first 5 calls must be admitted.
	for i := 0; i < 5; i++ {
		if !tb.Allow() {
			t.Fatalf("expected allow at iter %d", i)
		}
	}
	// The 6th call must be rejected.
	if tb.Allow() {
		t.Fatal("expected reject after bucket empty")
	}
	// After ~1s of refill at 1 tok/s, one more call should succeed.
	time.Sleep(1100 * time.Millisecond)
	if !tb.Allow() {
		t.Fatal("expected allow after refill")
	}
}

func TestAuditLogRingBuffer(t *testing.T) {
	log := NewAuditLog(3)
	for i := 0; i < 5; i++ {
		log.Append(AuditEntry{Provider: "x", Status: i})
	}
	got := log.Snapshot()
	if len(got) != 3 {
		t.Fatalf("expected 3 entries, got %d", len(got))
	}
	// The last 3 entries should be retained.
	if got[0].Status != 2 || got[2].Status != 4 {
		t.Fatalf("unexpected entries: %v", got)
	}
}

func TestApprovalLifecycle(t *testing.T) {
	mgr := NewApprovalManager()
	r := mgr.Submit("experiment_config", `{"foo":1}`)
	if r.Status != "pending" {
		t.Fatalf("expected pending got %s", r.Status)
	}
	if err := mgr.Decide(r.ID, "admin", "looks ok", true); err != nil {
		t.Fatalf("decide: %v", err)
	}
	got, _ := mgr.Get(r.ID)
	if got.Status != "approved" {
		t.Fatalf("expected approved got %s", got.Status)
	}
	// A second decision on the same approval must return an error.
	if err := mgr.Decide(r.ID, "x", "", true); err == nil {
		t.Fatal("expected error on double decide")
	}
}

func TestRateLimitMiddleware(t *testing.T) {
	// Mock upstream that immediately returns 200.
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write([]byte(`{"ok":true}`))
	}))
	defer upstream.Close()

	router := NewRouter([]Provider{
		{Name: "mock", BaseURL: upstream.URL, APIKeyEnv: "NONEXISTENT_KEY"},
	}, 0.5, 2, 16)

	h := router.HandleLLMRequest("mock", "/")
	mux := http.NewServeMux()
	mux.Handle("/m", h)
	srv := httptest.NewServer(mux)
	defer srv.Close()

	// The first two calls should be admitted (bucket capacity = 2).
	for i := 0; i < 2; i++ {
		resp, err := http.Post(srv.URL+"/m", "application/json", strings.NewReader("{}"))
		if err != nil {
			t.Fatalf("post: %v", err)
		}
		if resp.StatusCode != http.StatusOK {
			t.Fatalf("iter %d: expected 200 got %d", i, resp.StatusCode)
		}
		resp.Body.Close()
	}
	// The third call must be rate-limited with HTTP 429.
	resp, _ := http.Post(srv.URL+"/m", "application/json", strings.NewReader("{}"))
	if resp.StatusCode != http.StatusTooManyRequests {
		t.Fatalf("expected 429 got %d", resp.StatusCode)
	}
	resp.Body.Close()

	// The audit log should contain at least three entries.
	if len(router.audit.Snapshot()) < 3 {
		t.Fatal("audit log too short")
	}
}
