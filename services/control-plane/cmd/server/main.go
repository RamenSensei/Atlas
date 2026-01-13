// Command server runs the Atlas-MARS control plane.
//
// It connects to the Rust order-gateway over gRPC and exposes REST,
// Prometheus metrics, and pprof endpoints. HTTP requests are forwarded
// to the gateway; shutdown closes both the HTTP listener and the gRPC
// connection gracefully.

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
	"syscall"
	"time"

	"github.com/atlas-mars/control-plane/internal/api"
	"github.com/atlas-mars/control-plane/internal/gateway"
)

var (
	version   = "dev"
	buildTime = "unknown"
)

func main() {
	addr := flag.String("addr", ":9091", "HTTP listen address")
	gwAddr := flag.String("gateway", "127.0.0.1:50051", "Rust order-gateway gRPC address")
	flag.Parse()

	logger := slog.New(slog.NewJSONHandler(os.Stdout, &slog.HandlerOptions{
		Level: slog.LevelInfo,
	}))
	slog.SetDefault(logger)

	slog.Info("Atlas-MARS control plane (Phase 4) starting",
		"version", version, "buildTime", buildTime,
		"addr", *addr, "gateway", *gwAddr,
	)

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	// Signal handling.
	sigCh := make(chan os.Signal, 1)
	signal.Notify(sigCh, syscall.SIGINT, syscall.SIGTERM)
	go func() {
		sig := <-sigCh
		slog.Info("signal received", "sig", sig)
		cancel()
	}()

	// Dial the Rust gateway.
	gwCtx, gwCancel := context.WithTimeout(ctx, 5*time.Second)
	gw, err := gateway.Dial(gwCtx, *gwAddr)
	gwCancel()
	if err != nil {
		slog.Error("gateway dial failed", "error", err)
		os.Exit(1)
	}
	defer gw.Close()

	handlers := &api.Handlers{GW: gw}

	mux := http.NewServeMux()
	mux.HandleFunc("/healthz", handlers.HealthHandler)
	mux.HandleFunc("/metrics", metricsHandler)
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
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		_, _ = fmt.Fprintf(w, "Atlas-MARS control plane (version=%s)\n", version)
	})
	mux.Handle("/debug/pprof/", http.DefaultServeMux)

	srv := &http.Server{
		Addr:              *addr,
		Handler:           withLogging(mux),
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
