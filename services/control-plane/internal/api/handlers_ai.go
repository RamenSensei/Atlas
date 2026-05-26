// Handlers backed by the Python ai-gateway.
//
// Everything under /api/v1/{amm,web3,games,copilot,rag}/... is forwarded to
// the ai-gateway, with the /api/v1 prefix stripped, so the UI only ever
// talks to one origin. The system-info and ai-gateway health endpoints live
// here too because they wrap proxy.AIGateway.

package api

import (
	"bytes"
	"encoding/json"
	"io"
	"log/slog"
	"net/http"
	"strings"
	"time"
)

// AIProxyHandler returns an http.HandlerFunc that forwards every request
// rooted at prefix (e.g. "/api/v1") to the underlying ai-gateway after
// stripping prefix from the path.
//
// Example: POST /api/v1/amm/v2/swap is forwarded to POST {ai-gateway}/amm/v2/swap.
//
// If the ai-gateway is unreachable a 502 Bad Gateway is returned with the
// JSON body { "error": "ai-gateway unreachable", "code": "upstream" }.
func (h *Handlers) AIProxyHandler(prefix string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if h.AI == nil {
			writeJSONError(w, http.StatusServiceUnavailable, "ai-gateway not configured", "no_upstream")
			return
		}
		upstream := strings.TrimPrefix(r.URL.Path, prefix)
		if upstream == "" {
			upstream = "/"
		}
		if r.URL.RawQuery != "" {
			upstream = upstream + "?" + r.URL.RawQuery
		}

		var body io.Reader
		if r.Body != nil {
			body = r.Body
			defer r.Body.Close()
		}

		// Copy a small subset of headers so the upstream sees the right
		// content type. Everything else is intentionally dropped to avoid
		// leaking session cookies or auth.
		fwdHdr := http.Header{}
		if ct := r.Header.Get("Content-Type"); ct != "" {
			fwdHdr.Set("Content-Type", ct)
		}
		if accept := r.Header.Get("Accept"); accept != "" {
			fwdHdr.Set("Accept", accept)
		}

		status, hdr, respBody, err := h.AI.ProxyWithHeaders(r.Context(), r.Method, upstream, body, fwdHdr)
		if err != nil {
			slog.Warn("ai-gateway proxy failed", "method", r.Method, "path", upstream, "error", err)
			writeJSONError(w, http.StatusBadGateway, "ai-gateway unreachable", "upstream")
			return
		}

		// Preserve Content-Type (defaulting to JSON since ai-gateway speaks
		// JSON for the documented surface).
		if ct := hdr.Get("Content-Type"); ct != "" {
			w.Header().Set("Content-Type", ct)
		} else {
			w.Header().Set("Content-Type", "application/json")
		}
		w.WriteHeader(status)
		// Stream the body back as-is.
		_, _ = io.Copy(w, bytes.NewReader(respBody))
	}
}

// SystemInfoHandler returns a small JSON document describing the control
// plane and every backend it talks to. The frontend's "System" tab uses
// this to render a status grid.
func (h *Handlers) SystemInfoHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")

	services := []map[string]any{
		{
			"name":    "control-plane",
			"healthy": true,
			"address": r.Host,
		},
	}

	gatewayAddr := h.GatewayAddr
	if gatewayAddr == "" {
		gatewayAddr = "gRPC"
	}
	gatewayHealthy := false
	if h.GW != nil {
		ctx, cancel := withTimeout(r.Context(), 2*time.Second)
		_, err := h.GW.HealthCheck(ctx)
		cancel()
		gatewayHealthy = err == nil
	}
	services = append(services, map[string]any{
		"name":    "order-gateway",
		"healthy": gatewayHealthy,
		"address": gatewayAddr,
	})

	// ai-gateway
	if h.AI != nil && h.AI.BaseURL != "" {
		ctx, cancel := withTimeout(r.Context(), 2*time.Second)
		status, _, err := h.AI.Proxy(ctx, http.MethodGet, "/healthz", nil)
		cancel()
		ok := err == nil && status < 500
		services = append(services, map[string]any{
			"name":    "ai-gateway",
			"healthy": ok,
			"address": h.AI.BaseURL,
		})
	}

	resp := map[string]any{
		"version":  h.Version,
		"services": services,
	}
	_ = json.NewEncoder(w).Encode(resp)
}

// writeJSONError emits an { "error": ..., "code": ... } body with status.
func writeJSONError(w http.ResponseWriter, status int, msg, code string) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(map[string]string{
		"error": msg,
		"code":  code,
	})
}
