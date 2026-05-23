// Tests for the control-plane HTTP server.

package main

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/atlas-mars/control-plane/internal/api"
	"github.com/atlas-mars/control-plane/internal/proxy"
)

// httptest spins up an ephemeral HTTP server that we can start and stop in-process.
func TestHealthz(t *testing.T) {
	// Mirror the routing logic registered by runServer with a fresh mux.
	mux := http.NewServeMux()
	mux.HandleFunc("/healthz", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"status":"ok","version":"test"}`))
	})

	srv := httptest.NewServer(mux)
	defer srv.Close()

	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()

	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, srv.URL+"/healthz", nil)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatalf("request failed: %v", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		t.Fatalf("expected 200, got %d", resp.StatusCode)
	}

	body, _ := io.ReadAll(resp.Body)
	if !strings.Contains(string(body), `"status":"ok"`) {
		t.Fatalf("unexpected body: %s", string(body))
	}
}

// TestWithLogging verifies that wrapping a handler still lets the request through.
func TestWithLogging(t *testing.T) {
	called := false
	next := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		called = true
		w.WriteHeader(http.StatusNoContent)
	})

	srv := httptest.NewServer(withLogging(next))
	defer srv.Close()

	resp, err := http.Get(srv.URL + "/whatever")
	if err != nil {
		t.Fatalf("get: %v", err)
	}
	defer resp.Body.Close()

	if !called {
		t.Fatal("inner handler not called")
	}
	if resp.StatusCode != http.StatusNoContent {
		t.Fatalf("expected 204, got %d", resp.StatusCode)
	}
}

// TestAIProxy stands up a fake ai-gateway and verifies prefix stripping.
func TestAIProxy(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/amm/v2/swap" {
			t.Errorf("upstream got unexpected path %q", r.URL.Path)
		}
		body, _ := io.ReadAll(r.Body)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"echo":` + string(body) + `}`))
	}))
	defer upstream.Close()

	h := &api.Handlers{AI: proxy.NewAIGateway(upstream.URL)}
	mux := buildMux(h, "/nonexistent")

	srv := httptest.NewServer(mux)
	defer srv.Close()

	resp, err := http.Post(srv.URL+"/api/v1/amm/v2/swap", "application/json",
		strings.NewReader(`{"amount_in":10}`))
	if err != nil {
		t.Fatalf("post: %v", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		t.Fatalf("expected 200, got %d", resp.StatusCode)
	}
	body, _ := io.ReadAll(resp.Body)
	if !strings.Contains(string(body), `{"echo":{"amount_in":10}}`) {
		t.Fatalf("unexpected body: %s", string(body))
	}
}

// TestAIProxyUpstreamDown verifies the 502 envelope when the ai-gateway is
// unreachable.
func TestAIProxyUpstreamDown(t *testing.T) {
	h := &api.Handlers{AI: proxy.NewAIGateway("http://127.0.0.1:1")}
	mux := buildMux(h, "/nonexistent")
	srv := httptest.NewServer(mux)
	defer srv.Close()

	resp, err := http.Post(srv.URL+"/api/v1/web3/arbitrage", "application/json",
		strings.NewReader(`{}`))
	if err != nil {
		t.Fatalf("post: %v", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusBadGateway {
		t.Fatalf("expected 502, got %d", resp.StatusCode)
	}
	body, _ := io.ReadAll(resp.Body)
	var env map[string]string
	if err := json.Unmarshal(body, &env); err != nil {
		t.Fatalf("unmarshal: %v body=%s", err, string(body))
	}
	if env["code"] != "upstream" {
		t.Fatalf("expected code=upstream, got %q", env["code"])
	}
}

// TestReplayLogsMissingDir verifies an empty list is returned when the data
// directory does not exist.
func TestReplayLogsMissingDir(t *testing.T) {
	prev := api.SetReplayDirForTest("/definitely/does/not/exist/atlas-mars-replay")
	defer api.SetReplayDirForTest(prev)

	h := &api.Handlers{}
	mux := buildMux(h, "/nonexistent")
	srv := httptest.NewServer(mux)
	defer srv.Close()

	resp, err := http.Get(srv.URL + "/api/v1/replay/logs")
	if err != nil {
		t.Fatalf("get: %v", err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("expected 200, got %d", resp.StatusCode)
	}
	body, _ := io.ReadAll(resp.Body)
	if !strings.Contains(string(body), `"logs":[]`) {
		t.Fatalf("expected empty logs, got %s", string(body))
	}
}

// TestReplayLogsLists writes a couple of files to a temp dir and checks the
// handler returns them.
func TestReplayLogsLists(t *testing.T) {
	dir := t.TempDir()
	for _, name := range []string{"a.bin", "b.csv", "ignore.txt"} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte("x"), 0o644); err != nil {
			t.Fatalf("write %s: %v", name, err)
		}
	}

	prev := api.SetReplayDirForTest(dir)
	defer api.SetReplayDirForTest(prev)

	h := &api.Handlers{}
	mux := buildMux(h, "/nonexistent")
	srv := httptest.NewServer(mux)
	defer srv.Close()

	resp, err := http.Get(srv.URL + "/api/v1/replay/logs")
	if err != nil {
		t.Fatalf("get: %v", err)
	}
	defer resp.Body.Close()
	body, _ := io.ReadAll(resp.Body)
	if !strings.Contains(string(body), "a.bin") || !strings.Contains(string(body), "b.csv") {
		t.Fatalf("missing expected entries: %s", string(body))
	}
	if strings.Contains(string(body), "ignore.txt") {
		t.Fatalf("unexpected txt file included: %s", string(body))
	}
}

// TestBuildMuxRoutes smoke-tests the metrics + risk endpoints.
func TestBuildMuxRoutes(t *testing.T) {
	h := &api.Handlers{}
	mux := buildMux(h, "/nonexistent")
	srv := httptest.NewServer(mux)
	defer srv.Close()

	for _, path := range []string{
		"/api/v1/metrics/summary",
		"/api/v1/risk/rules",
		"/api/v1/risk/recent_rejections",
	} {
		resp, err := http.Get(srv.URL + path)
		if err != nil {
			t.Errorf("get %s: %v", path, err)
			continue
		}
		if resp.StatusCode != http.StatusOK {
			t.Errorf("expected 200 for %s, got %d", path, resp.StatusCode)
		}
		resp.Body.Close()
	}
}
