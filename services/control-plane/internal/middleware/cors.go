// Package middleware contains HTTP middlewares used by cmd/server/main.
//
// CORS handles same-origin and a configurable allow-list (typically the
// Vite dev server at http://localhost:5173). The implementation is small —
// it is not a general-purpose CORS library — but it is enough for the
// trusted-frontend / single-aggregator model the project uses.

package middleware

import (
	"net/http"
	"strings"
)

// CORS returns a middleware that adds permissive CORS headers for any
// origin in allowedOrigins. Same-origin requests pass through unchanged.
//
// Pre-flight (OPTIONS) requests are short-circuited with 204 No Content
// and the appropriate Access-Control-Allow-* headers when the origin is
// whitelisted.
//
// allowedOrigins may contain literal origins (e.g. http://localhost:5173)
// or the special value "*" which means "allow any origin". An empty slice
// disables CORS entirely.
func CORS(allowedOrigins []string, next http.Handler) http.Handler {
	allowed := normalizeOrigins(allowedOrigins)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		origin := r.Header.Get("Origin")
		if origin != "" {
			if allowed["*"] || allowed[strings.ToLower(origin)] {
				w.Header().Set("Access-Control-Allow-Origin", origin)
				w.Header().Set("Vary", "Origin")
				w.Header().Set("Access-Control-Allow-Credentials", "true")
				w.Header().Set("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS")
				// Reflect Access-Control-Request-Headers so pre-flight survives any
				// reasonable client; default to the common ones.
				reqHdrs := r.Header.Get("Access-Control-Request-Headers")
				if reqHdrs == "" {
					reqHdrs = "Content-Type, Authorization"
				}
				w.Header().Set("Access-Control-Allow-Headers", reqHdrs)
				w.Header().Set("Access-Control-Max-Age", "600")
			}
		}

		if r.Method == http.MethodOptions {
			// Pre-flight: respond immediately.
			w.WriteHeader(http.StatusNoContent)
			return
		}
		next.ServeHTTP(w, r)
	})
}

// normalizeOrigins lower-cases and de-dupes the allow-list into a set.
func normalizeOrigins(origins []string) map[string]bool {
	out := map[string]bool{}
	for _, o := range origins {
		o = strings.TrimSpace(strings.ToLower(o))
		if o == "" {
			continue
		}
		out[o] = true
	}
	return out
}
