// Command server runs the Atlas-MARS control plane.
//
// It is the single origin the web UI talks to. It:
//
//   - connects to the Rust order-gateway over gRPC (trading hot path),
//   - HTTP-proxies /api/v1/{amm,web3,games,copilot,rag}/... to the Python
//     ai-gateway,
//   - serves the static UI bundle from --ui-dist as an SPA fallback,
//   - exposes Prometheus metrics, pprof, and a few synthetic admin endpoints
//     (system info, replay log listing, metrics summary, risk rules).
//
// The control plane stays up even when the order-gateway is unreachable;
// trading endpoints then return 503 while the AI / Web3 / committee plane
// remains usable.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"log/slog"
	"net/http"
	_ "net/http/pprof"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"github.com/atlas-mars/control-plane/internal/api"
	"github.com/atlas-mars/control-plane/internal/gateway"
	"github.com/atlas-mars/control-plane/internal/middleware"
	"github.com/atlas-mars/control-plane/internal/proxy"
)

var (
	version   = "dev"
	buildTime = "unknown"
)

func main() {
	addr := flag.String("addr", ":9091", "HTTP listen address")
	gwAddr := flag.String("gateway", "127.0.0.1:50051", "Rust order-gateway gRPC address")
	aiURL := flag.String("ai-gateway-url", "http://127.0.0.1:9095",
		"Python ai-gateway base URL")
	uiDist := flag.String("ui-dist", "./ui/dist",
		"Directory containing the built UI bundle to serve as fallback")
	corsOrigins := flag.String("cors-allowed-origins",
		"http://localhost:5173,http://localhost:9091",
		"Comma-separated list of allowed CORS origins, or * to allow all")
	metricsURL := flag.String("metrics-url", "",
		"Optional Prometheus metrics endpoint (e.g. http://127.0.0.1:9092/metrics)")
	flag.Parse()

	logger := slog.New(slog.NewJSONHandler(os.Stdout, &slog.HandlerOptions{
		Level: slog.LevelInfo,
	}))
	slog.SetDefault(logger)

	slog.Info("Atlas-MARS control plane starting",
		"version", version, "buildTime", buildTime,
		"addr", *addr, "gateway", *gwAddr,
		"ai_gateway", *aiURL, "ui_dist", *uiDist,
	)

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	sigCh := make(chan os.Signal, 1)
	signal.Notify(sigCh, syscall.SIGINT, syscall.SIGTERM)
	go func() {
		sig := <-sigCh
		slog.Info("signal received", "sig", sig)
		cancel()
	}()

	// Dial the Rust gateway. The control plane stays up even if the gateway
	// is unreachable so the UI and AI / Web3 endpoints remain usable in a
	// degraded mode (trading endpoints return 503 until the gateway is
	// back).
	var gw *gateway.Client
	gwCtx, gwCancel := context.WithTimeout(ctx, 5*time.Second)
	gwDialed, err := gateway.Dial(gwCtx, *gwAddr)
	gwCancel()
	if err != nil {
		slog.Warn("gateway dial failed; continuing in degraded mode",
			"error", err, "gateway", *gwAddr)
	} else {
		gw = gwDialed
		defer gw.Close()
	}

	ai := proxy.NewAIGateway(*aiURL)

	handlers := &api.Handlers{
		GW:          gw,
		AI:          ai,
		Version:     version,
		GatewayAddr: *gwAddr,
		MetricsURL:  *metricsURL,
	}

	mux := buildMux(handlers, *uiDist)

	corsList := splitAndTrim(*corsOrigins)
	wrapped := withLogging(middleware.CORS(corsList, mux))

	srv := &http.Server{
		Addr:              *addr,
		Handler:           wrapped,
		ReadHeaderTimeout: 5 * time.Second,
		ReadTimeout:       30 * time.Second,
		WriteTimeout:      30 * time.Second,
		IdleTimeout:       120 * time.Second,
	}

	serverErr := make(chan error, 1)
	go func() {
		slog.Info("HTTP server listening", "addr", *addr)
		if err := srv.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			serverErr <- err
		}
		close(serverErr)
	}()

	select {
	case <-ctx.Done():
		slog.Info("context done, shutting down")
		shutdownCtx, c := context.WithTimeout(context.Background(), 30*time.Second)
		defer c()
		if err := srv.Shutdown(shutdownCtx); err != nil {
			slog.Error("shutdown error", "error", err)
		}
	case err, ok := <-serverErr:
		if ok && err != nil {
			slog.Error("server error", "error", err)
			os.Exit(1)
		}
	}
	slog.Info("control-plane exited cleanly")
}

// buildMux constructs the HTTP route table. Extracted to a helper for tests.
func buildMux(handlers *api.Handlers, uiDist string) *http.ServeMux {
	mux := http.NewServeMux()

	// Health and metadata.
	mux.HandleFunc("/healthz", handlers.HealthHandler)
	mux.HandleFunc("/metrics", metricsHandler)
	mux.HandleFunc("/api/v1/system/info", handlers.SystemInfoHandler)

	// Trading (existing).
	mux.HandleFunc("/api/v1/orders", func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodPost {
			handlers.PlaceOrderHandler(w, r)
			return
		}
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
	})
	mux.HandleFunc("/api/v1/orders/", func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodDelete {
			handlers.CancelOrderHandler(w, r)
			return
		}
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
	})
	mux.HandleFunc("/api/v1/kill-switch", func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		handlers.KillSwitchHandler(w, r)
	})
	mux.HandleFunc("/api/v1/book/snapshot", handlers.BookSnapshotHandler)
	mux.HandleFunc("/api/v1/quant/microstructure", handlers.QuantMicrostructureHandler)
	mux.HandleFunc("/api/v1/quant/execution-plan", handlers.QuantExecutionPlanHandler)
	mux.HandleFunc("/api/v1/quant/research", handlers.QuantResearchHandler)
	mux.HandleFunc("/api/v1/quant/universe", handlers.QuantUniverseHandler)

	// AI / Web3 / games / copilot / rag — proxy to ai-gateway.
	aiProxy := handlers.AIProxyHandler("/api/v1")
	mux.HandleFunc("/api/v1/amm/", aiProxy)
	mux.HandleFunc("/api/v1/web3/", aiProxy)
	mux.HandleFunc("/api/v1/games/", aiProxy)
	mux.HandleFunc("/api/v1/copilot/", aiProxy)
	mux.HandleFunc("/api/v1/rag/", aiProxy)

	// Direct admin endpoints.
	mux.HandleFunc("/api/v1/replay/logs", handlers.ReplayLogsHandler)
	mux.HandleFunc("/api/v1/replay/run", handlers.ReplayRunHandler)
	mux.HandleFunc("/api/v1/metrics/summary", handlers.MetricsSummaryHandler)
	mux.HandleFunc("/api/v1/risk/rules", handlers.RiskRulesHandler)
	mux.HandleFunc("/api/v1/risk/recent_rejections", handlers.RiskRecentRejectionsHandler)
	mux.HandleFunc("/api/v1/fills/recent", handlers.RecentFillsHandler)

	// pprof debug endpoints under /debug/pprof/.
	mux.Handle("/debug/pprof/", http.DefaultServeMux)

	// Static SPA as the catch-all root. Anything that doesn't match an
	// /api/, /healthz, /metrics, /debug/, or /ws/ route is treated as a UI
	// path and either resolved from uiDist or falls back to index.html.
	mux.Handle("/", middleware.StaticSPA(uiDist))

	return mux
}

func splitAndTrim(csv string) []string {
	if csv == "" {
		return nil
	}
	parts := strings.Split(csv, ",")
	out := make([]string, 0, len(parts))
	for _, p := range parts {
		s := strings.TrimSpace(p)
		if s != "" {
			out = append(out, s)
		}
	}
	return out
}

func metricsHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "text/plain; version=0.0.4")
	_, _ = fmt.Fprintln(w, "# HELP atlas_control_plane_up 1 if up")
	_, _ = fmt.Fprintln(w, "# TYPE atlas_control_plane_up gauge")
	_, _ = fmt.Fprintln(w, "atlas_control_plane_up 1")
}

func withLogging(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		start := time.Now()
		next.ServeHTTP(w, r)
		slog.Info("http request",
			"method", r.Method,
			"path", r.URL.Path,
			"elapsed_ms", time.Since(start).Milliseconds(),
		)
	})
}

// Keep the json import in use.
var _ = json.RawMessage{}
