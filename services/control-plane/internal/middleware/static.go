// Static file handler with SPA fallback.
//
// The control-plane serves the built UI at the root path: any request that
// does not match an API route, /healthz, /metrics, /debug/, or /ws/ is
// either served as a static file from --ui-dist or, if no such file
// exists, falls through to index.html so the React Router takes over.

package middleware

import (
	"net/http"
	"os"
	"path"
	"path/filepath"
	"strings"
)

// StaticSPA returns an http.HandlerFunc that serves files from dir.
//
// If a request path corresponds to a real file inside dir, that file is
// served verbatim. Otherwise — and provided the path does not start with
// one of the reserved API/infra prefixes — index.html is served instead so
// the SPA's client-side router can resolve the route.
//
// If dir does not exist on disk the handler returns 404 with a helpful
// message; this is the expected behaviour in development before
// `make ui-build` has been run.
func StaticSPA(dir string) http.HandlerFunc {
	// Cache whether the dir exists at startup; we re-check on each request
	// so the user can run `make ui-build` without restarting the server.
	return func(w http.ResponseWriter, r *http.Request) {
		// Only handle GET / HEAD.
		if r.Method != http.MethodGet && r.Method != http.MethodHead {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}

		// Reserve prefixes that should never be served by the static
		// handler. This is a belt-and-braces check; cmd/server registers
		// them on the mux explicitly already.
		if isReservedPrefix(r.URL.Path) {
			http.NotFound(w, r)
			return
		}

		if _, err := os.Stat(dir); err != nil {
			w.Header().Set("Content-Type", "text/plain; charset=utf-8")
			w.WriteHeader(http.StatusNotFound)
			_, _ = w.Write([]byte("UI not built — run `make ui-build`\n"))
			return
		}

		// Resolve the request path safely inside dir.
		clean := path.Clean(r.URL.Path)
		if clean == "/" {
			clean = "/index.html"
		}
		full := filepath.Join(dir, filepath.FromSlash(clean))

		// Prevent escape via .. — full must remain inside dir.
		absDir, _ := filepath.Abs(dir)
		absFull, _ := filepath.Abs(full)
		if !strings.HasPrefix(absFull, absDir) {
			http.NotFound(w, r)
			return
		}

		if info, err := os.Stat(full); err == nil && !info.IsDir() {
			http.ServeFile(w, r, full)
			return
		}

		// Fallback to index.html so the SPA can take over.
		idx := filepath.Join(dir, "index.html")
		if _, err := os.Stat(idx); err == nil {
			http.ServeFile(w, r, idx)
			return
		}
		http.NotFound(w, r)
	}
}

// isReservedPrefix reports whether p starts with one of the prefixes that
// must be handled by an API/infra route rather than the static handler.
func isReservedPrefix(p string) bool {
	for _, pre := range []string{"/api/", "/healthz", "/metrics", "/debug/", "/ws/"} {
		if p == pre || strings.HasPrefix(p, pre) {
			return true
		}
	}
	return false
}
