// Package gateway provides the LLM gateway: request routing, rate
// limiting, audit logging, and a human-approval queue.
//
// Direct client calls to Anthropic/OpenAI would lead to runaway cost,
// vendor-side rate-limit storms, and no audit trail. The gateway
// centralises a token-bucket limiter, an audit ring buffer, and provider
// routing (for future failover).
//
// A human-approval gate guards high-risk actions: LLM-generated
// experiment configs must be reviewed before they reach downstream
// systems.
//
// The implementation depends only on the standard library.

package gateway

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httputil"
	"net/url"
	"sync"
	"sync/atomic"
	"time"
)

// =============================================================================
// Token-bucket rate limiter.
// -----------------------------------------------------------------------------
// Classic algorithm: R tokens generated per second, bucket capacity B.
// Each request consumes one token; if the bucket is empty the request is
// rejected with HTTP 429.
// =============================================================================

// TokenBucket is a simple token-bucket rate limiter.
type TokenBucket struct {
	mu         sync.Mutex
	capacity   float64
	tokens     float64
	refillRate float64 // tokens/sec
	lastRefill time.Time
}

// NewTokenBucket creates a TokenBucket with the given capacity and refill rate.
func NewTokenBucket(capacity, refillRate float64) *TokenBucket {
	return &TokenBucket{
		capacity:   capacity,
		tokens:     capacity,
		refillRate: refillRate,
		lastRefill: time.Now(),
	}
}

// Allow attempts to consume one token. It returns true if the request is
// admitted and false if it is rate limited.
func (tb *TokenBucket) Allow() bool {
	tb.mu.Lock()
	defer tb.mu.Unlock()
	now := time.Now()
	elapsed := now.Sub(tb.lastRefill).Seconds()
	tb.lastRefill = now
	tb.tokens += elapsed * tb.refillRate
	if tb.tokens > tb.capacity {
		tb.tokens = tb.capacity
	}
	if tb.tokens >= 1 {
		tb.tokens--
		return true
	}
	return false
}

// =============================================================================
// Audit log.
// -----------------------------------------------------------------------------
// Every LLM call (request + response + cost + latency) is appended to a
// ring buffer that a background consumer can flush to disk, Postgres, or
// Loki. The in-memory ring buffer keeps the gateway dependency-free.
// =============================================================================

// AuditEntry is a single audit record.
type AuditEntry struct {
	Timestamp time.Time `json:"ts"`
	Provider  string    `json:"provider"`
	Model     string    `json:"model"`
	Endpoint  string    `json:"endpoint"`
	Client    string    `json:"client"`
	Status    int       `json:"status"`
	LatencyMs int64     `json:"latency_ms"`
	BytesIn   int       `json:"bytes_in"`
	BytesOut  int       `json:"bytes_out"`
	Error     string    `json:"error,omitempty"`
}

// AuditLog is a bounded ring buffer of AuditEntry.
type AuditLog struct {
	mu      sync.Mutex
	entries []AuditEntry
	capacity int
}

// NewAuditLog creates an AuditLog with the given capacity.
func NewAuditLog(capacity int) *AuditLog {
	return &AuditLog{capacity: capacity}
}

// Append records a new entry, dropping the oldest entry once capacity is exceeded.
func (a *AuditLog) Append(e AuditEntry) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.entries = append(a.entries, e)
	if len(a.entries) > a.capacity {
		a.entries = a.entries[len(a.entries)-a.capacity:]
	}
}

// Snapshot returns a copy of all entries currently held.
func (a *AuditLog) Snapshot() []AuditEntry {
	a.mu.Lock()
	defer a.mu.Unlock()
	out := make([]AuditEntry, len(a.entries))
	copy(out, a.entries)
	return out
}

// =============================================================================
// Provider configuration.
// =============================================================================

// Provider configures one upstream LLM provider.
type Provider struct {
	Name      string
	BaseURL   string // e.g. https://api.anthropic.com
	APIKeyEnv string // env var name holding the API key, e.g. ANTHROPIC_API_KEY
}

// =============================================================================
// Router.
// =============================================================================

// Router is the LLM gateway router.
type Router struct {
	providers   map[string]Provider
	limiter     *TokenBucket
	audit       *AuditLog
	approvalMgr *ApprovalManager
	requestSeq  atomic.Uint64
}

// NewRouter constructs a Router with the given providers, rate limit, and
// audit-log capacity.
func NewRouter(
	providers []Provider,
	rps float64,
	burst float64,
	auditCapacity int,
) *Router {
	pm := make(map[string]Provider, len(providers))
	for _, p := range providers {
		pm[p.Name] = p
	}
	return &Router{
		providers:   pm,
		limiter:     NewTokenBucket(burst, rps),
		audit:       NewAuditLog(auditCapacity),
		approvalMgr: NewApprovalManager(),
	}
}

// HandleLLMRequest returns an http.HandlerFunc that rate-limits, forwards
// to the named provider, and records an audit entry.
//
// providerName is the registered provider ("anthropic" or "openai").
// upstreamPath is the upstream URL path ("/v1/messages" or "/v1/chat/completions").
func (r *Router) HandleLLMRequest(providerName, upstreamPath string) http.HandlerFunc {
	return func(w http.ResponseWriter, req *http.Request) {
		start := time.Now()
		entry := AuditEntry{
			Timestamp: start,
			Provider:  providerName,
			Endpoint:  upstreamPath,
			Client:    req.RemoteAddr,
		}

		// 1) Rate limit.
		if !r.limiter.Allow() {
			http.Error(w, "rate limit exceeded", http.StatusTooManyRequests)
			entry.Status = http.StatusTooManyRequests
			entry.Error = "rate_limited"
			entry.LatencyMs = time.Since(start).Milliseconds()
			r.audit.Append(entry)
			return
		}

		// 2) Look up provider config.
		p, ok := r.providers[providerName]
		if !ok {
			http.Error(w, "unknown provider", http.StatusBadRequest)
			entry.Status = http.StatusBadRequest
			entry.Error = "unknown_provider"
			r.audit.Append(entry)
			return
		}

		// 3) Forward to upstream via httputil reverse proxy.
		upstream, err := url.Parse(p.BaseURL)
		if err != nil {
			http.Error(w, "bad provider config", http.StatusInternalServerError)
			entry.Status = http.StatusInternalServerError
			entry.Error = err.Error()
			r.audit.Append(entry)
			return
		}

		proxy := httputil.NewSingleHostReverseProxy(upstream)
		origDirector := proxy.Director
		proxy.Director = func(rq *http.Request) {
			origDirector(rq)
			rq.URL.Path = upstreamPath
			rq.Host = upstream.Host
			// Inject API key from environment.
			if apiKey := getenv(p.APIKeyEnv); apiKey != "" {
				if providerName == "anthropic" {
					rq.Header.Set("x-api-key", apiKey)
					rq.Header.Set("anthropic-version", "2023-06-01")
				} else {
					rq.Header.Set("Authorization", "Bearer "+apiKey)
				}
			}
		}
		// Capture the response status for the audit entry.
		proxy.ModifyResponse = func(resp *http.Response) error {
			entry.Status = resp.StatusCode
			entry.LatencyMs = time.Since(start).Milliseconds()
			if resp.ContentLength > 0 {
				entry.BytesOut = int(resp.ContentLength)
			}
			r.audit.Append(entry)
			return nil
		}
		proxy.ErrorHandler = func(rw http.ResponseWriter, _ *http.Request, err error) {
			entry.Status = http.StatusBadGateway
			entry.Error = err.Error()
			entry.LatencyMs = time.Since(start).Milliseconds()
			r.audit.Append(entry)
			http.Error(rw, err.Error(), http.StatusBadGateway)
		}
		proxy.ServeHTTP(w, req)
	}
}

// AuditHandler serves GET /audit and returns the most recent audit entries.
func (r *Router) AuditHandler(w http.ResponseWriter, req *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(r.audit.Snapshot())
}

// =============================================================================
// Approval manager: human-approval gate.
// -----------------------------------------------------------------------------
// High-risk actions (such as actually running an LLM-generated
// experiment_config) are submitted to an approval queue and held until an
// admin approves them.
// =============================================================================

// ApprovalRequest is a single pending approval item.
type ApprovalRequest struct {
	ID         string    `json:"id"`
	CreatedAt  time.Time `json:"created_at"`
	Kind       string    `json:"kind"`     // e.g. "experiment_config"
	Payload    string    `json:"payload"`  // raw JSON string
	Status     string    `json:"status"`   // "pending" | "approved" | "rejected"
	ReviewedBy string    `json:"reviewed_by,omitempty"`
	Comment    string    `json:"comment,omitempty"`
}

// ApprovalManager keeps approval state in memory. Production deployments
// should back this with Postgres.
type ApprovalManager struct {
	mu       sync.RWMutex
	requests map[string]*ApprovalRequest
	seq      atomic.Uint64
}

// NewApprovalManager creates an empty ApprovalManager.
func NewApprovalManager() *ApprovalManager {
	return &ApprovalManager{requests: make(map[string]*ApprovalRequest)}
}

// Submit enqueues a new pending approval and returns it.
func (m *ApprovalManager) Submit(kind, payload string) *ApprovalRequest {
	id := fmt.Sprintf("appr-%d-%d", time.Now().Unix(), m.seq.Add(1))
	r := &ApprovalRequest{
		ID: id, CreatedAt: time.Now(),
		Kind: kind, Payload: payload, Status: "pending",
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	m.requests[id] = r
	return r
}

// Get returns an approval by id.
func (m *ApprovalManager) Get(id string) (*ApprovalRequest, bool) {
	m.mu.RLock()
	defer m.mu.RUnlock()
	r, ok := m.requests[id]
	return r, ok
}

// Decide approves or rejects a pending approval. It returns an error if the
// id is unknown or if a decision has already been recorded.
func (m *ApprovalManager) Decide(id, reviewer, comment string, approved bool) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	r, ok := m.requests[id]
	if !ok {
		return errors.New("not found")
	}
	if r.Status != "pending" {
		return errors.New("already decided: " + r.Status)
	}
	if approved {
		r.Status = "approved"
	} else {
		r.Status = "rejected"
	}
	r.ReviewedBy = reviewer
	r.Comment = comment
	return nil
}

// List returns all approval requests; intended for use by an admin UI.
func (m *ApprovalManager) List() []*ApprovalRequest {
	m.mu.RLock()
	defer m.mu.RUnlock()
	out := make([]*ApprovalRequest, 0, len(m.requests))
	for _, r := range m.requests {
		out = append(out, r)
	}
	return out
}

// ApprovalsRouter serves GET (list) and POST (submit) on /approvals.
func (r *Router) ApprovalsRouter(w http.ResponseWriter, req *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	switch req.Method {
	case http.MethodGet:
		_ = json.NewEncoder(w).Encode(r.approvalMgr.List())
	case http.MethodPost:
		var body struct {
			Kind    string `json:"kind"`
			Payload string `json:"payload"`
		}
		if err := json.NewDecoder(req.Body).Decode(&body); err != nil {
			http.Error(w, err.Error(), http.StatusBadRequest)
			return
		}
		ar := r.approvalMgr.Submit(body.Kind, body.Payload)
		_ = json.NewEncoder(w).Encode(ar)
	default:
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
	}
}

// DecideHandler serves POST /approvals/decide?id=X with body
// {approved, reviewer, comment}.
func (r *Router) DecideHandler(w http.ResponseWriter, req *http.Request) {
	if req.Method != http.MethodPost {
		http.Error(w, "POST required", http.StatusMethodNotAllowed)
		return
	}
	id := req.URL.Query().Get("id")
	if id == "" {
		http.Error(w, "id required", http.StatusBadRequest)
		return
	}
	var body struct {
		Approved bool   `json:"approved"`
		Reviewer string `json:"reviewer"`
		Comment  string `json:"comment"`
	}
	if err := json.NewDecoder(req.Body).Decode(&body); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	if err := r.approvalMgr.Decide(id, body.Reviewer, body.Comment, body.Approved); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

// =============================================================================
// Helpers.
// =============================================================================

func getenv(name string) string {
	return _osGetenv(name)
}
