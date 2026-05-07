// Command server runs the Atlas-MARS LLM Gateway.
//
// It serves an HTTP API:
//
//	POST     /v1/anthropic/messages    proxy to Anthropic Messages API
//	POST     /v1/openai/chat           proxy to OpenAI Chat Completions
//	GET      /audit                    recent LLM call audit log
//	GET/POST /approvals                human-approval queue
//	POST     /approvals/decide?id=X    approve or reject a request
//	GET      /healthz                  health check
//
// All proxied calls are subject to rate limiting and audit logging.
//
// Required environment variables:
//
//	ANTHROPIC_API_KEY
//	OPENAI_API_KEY

package main

import (
	"context"
	"errors"
	"flag"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	gateway "github.com/atlas-mars/llm-gateway/internal"
)

func main() {
	addr := flag.String("addr", ":9094", "HTTP listen address")
	rps := flag.Float64("rps", 5.0, "requests per second per provider")
	burst := flag.Float64("burst", 10.0, "rate-limit burst")
	flag.Parse()

	slog.SetDefault(slog.New(slog.NewJSONHandler(os.Stdout, &slog.HandlerOptions{Level: slog.LevelInfo})))
	slog.Info("Atlas-MARS llm-gateway starting", "addr", *addr, "rps", *rps, "burst", *burst)

	providers := []gateway.Provider{
		{Name: "anthropic", BaseURL: "https://api.anthropic.com", APIKeyEnv: "ANTHROPIC_API_KEY"},
		{Name: "openai", BaseURL: "https://api.openai.com", APIKeyEnv: "OPENAI_API_KEY"},
	}
	router := gateway.NewRouter(providers, *rps, *burst, 1024)

	mux := http.NewServeMux()
	mux.HandleFunc("/healthz", func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write([]byte(`{"status":"ok"}`))
	})
	mux.HandleFunc("/v1/anthropic/messages", router.HandleLLMRequest("anthropic", "/v1/messages"))
	mux.HandleFunc("/v1/openai/chat", router.HandleLLMRequest("openai", "/v1/chat/completions"))
	mux.HandleFunc("/audit", router.AuditHandler)
	mux.HandleFunc("/approvals", router.ApprovalsRouter)
	mux.HandleFunc("/approvals/decide", router.DecideHandler)

	srv := &http.Server{
		Addr:              *addr,
		Handler:           mux,
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       60 * time.Second,
		WriteTimeout:      60 * time.Second,
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go func() {
		sigCh := make(chan os.Signal, 1)
		signal.Notify(sigCh, syscall.SIGINT, syscall.SIGTERM)
		sig := <-sigCh
		slog.Info("shutdown signal", "sig", sig)
		cancel()
	}()

	errCh := make(chan error, 1)
	go func() {
		slog.Info("HTTP listening", "addr", *addr)
		if err := srv.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			errCh <- err
		}
		close(errCh)
	}()

	select {
	case <-ctx.Done():
		shutdownCtx, c := context.WithTimeout(context.Background(), 10*time.Second)
		defer c()
		_ = srv.Shutdown(shutdownCtx)
	case err, ok := <-errCh:
		if ok && err != nil {
			slog.Error("server", "error", err)
			os.Exit(1)
		}
	}
	slog.Info("llm-gateway exited cleanly")
}
