// Package proxy contains HTTP forwarders that turn the control-plane into
// a single aggregator entrypoint for the frontend.
//
// The AI surfaces (AMM, web3, games, copilot, RAG) live in a Python
// ai-gateway process; this package proxies them transparently so the UI
// only ever talks to one origin.

package proxy

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"net/http"
	"time"
)

// AIGateway is a thin HTTP forwarder pointed at the Python ai-gateway.
//
// BaseURL is the root URL (e.g. http://127.0.0.1:9095) and HTTPClient is the
// HTTP client used to perform the upstream request. Both fields are exported
// so callers can swap them out (notably in tests).
type AIGateway struct {
	// BaseURL is the upstream ai-gateway origin without a trailing slash.
	BaseURL string
	// HTTPClient is the client used to issue upstream requests.
	HTTPClient *http.Client
}

// NewAIGateway returns an AIGateway with sane HTTP client defaults.
//
// The default timeout is 10 seconds which is generous enough for LLM-backed
// committee.investigate calls while still failing fast on a dead upstream.
func NewAIGateway(url string) *AIGateway {
	return &AIGateway{
		BaseURL: url,
		HTTPClient: &http.Client{
			Timeout: 10 * time.Second,
		},
	}
}

// Proxy forwards an HTTP request to the ai-gateway and returns the upstream
// status code together with the fully buffered response body.
//
// The body is buffered (rather than streamed back through an io.Reader) so
// callers can decide whether to surface it verbatim or re-wrap it on error.
// Content-Type from the upstream is available via ProxyWithHeaders when the
// caller needs it.
func (a *AIGateway) Proxy(ctx context.Context, method, path string, body io.Reader) (int, []byte, error) {
	status, _, respBody, err := a.ProxyWithHeaders(ctx, method, path, body, nil)
	return status, respBody, err
}

// ProxyWithHeaders is identical to Proxy but returns the upstream response
// headers in addition to the status and body. Useful for preserving
// Content-Type or other metadata downstream. The in headers (if any) are
// added to the outgoing request.
func (a *AIGateway) ProxyWithHeaders(ctx context.Context, method, path string, body io.Reader, in http.Header) (int, http.Header, []byte, error) {
	if a.HTTPClient == nil {
		a.HTTPClient = &http.Client{Timeout: 10 * time.Second}
	}
	url := a.BaseURL + path

	// Buffer the request body once so the outgoing reader is restartable.
	var reqBody io.Reader
	if body != nil {
		buf, err := io.ReadAll(body)
		if err != nil {
			return 0, nil, nil, fmt.Errorf("read request body: %w", err)
		}
		reqBody = bytes.NewReader(buf)
	}

	req, err := http.NewRequestWithContext(ctx, method, url, reqBody)
	if err != nil {
		return 0, nil, nil, fmt.Errorf("build request: %w", err)
	}
	if in != nil {
		for k, vs := range in {
			for _, v := range vs {
				req.Header.Add(k, v)
			}
		}
	}
	if req.Header.Get("Content-Type") == "" && reqBody != nil {
		req.Header.Set("Content-Type", "application/json")
	}

	resp, err := a.HTTPClient.Do(req)
	if err != nil {
		return 0, nil, nil, fmt.Errorf("upstream call %s %s: %w", method, url, err)
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return resp.StatusCode, resp.Header, nil, fmt.Errorf("read upstream body: %w", err)
	}
	return resp.StatusCode, resp.Header, respBody, nil
}
