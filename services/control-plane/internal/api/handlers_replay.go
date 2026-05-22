// Replay / backtest endpoints.
//
// The control plane is responsible for *listing* available replay logs on
// the local disk and for accepting a run request. Today the run side is a
// stub — it returns a mock checksum so the UI can exercise the flow — but
// the log listing is real so users can drop a file into ./data/replay and
// see it immediately.

package api

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"net/http"
	"os"
	"sort"
	"strings"
	"time"
)

// replayDir is where the control plane looks for replay logs. It is a var
// rather than a const so tests can override it.
var replayDir = "./data/replay"

// replayLogInfo is one row in the GET /api/v1/replay/logs response.
type replayLogInfo struct {
	Name      string    `json:"name"`
	SizeBytes int64     `json:"size_bytes"`
	Modified  time.Time `json:"modified"`
	// Events is intentionally a *int so it serialises as `null` when the
	// log has not been indexed yet (matches the contract).
	Events *int `json:"events"`
}

// replayLogsResponse is the envelope of GET /api/v1/replay/logs.
type replayLogsResponse struct {
	Logs []replayLogInfo `json:"logs"`
}

// ReplayLogsHandler scans the replay directory and returns every .bin,
// .parquet, and .csv file it finds. A missing directory is treated as an
// empty list so the UI does not have to special-case fresh installs.
func (h *Handlers) ReplayLogsHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}

	logs := []replayLogInfo{}

	entries, err := os.ReadDir(replayDir)
	if err == nil {
		for _, e := range entries {
			if e.IsDir() {
				continue
			}
			name := e.Name()
			lower := strings.ToLower(name)
			if !(strings.HasSuffix(lower, ".bin") ||
				strings.HasSuffix(lower, ".parquet") ||
				strings.HasSuffix(lower, ".csv")) {
				continue
			}
			info, err := e.Info()
			if err != nil {
				continue
			}
			logs = append(logs, replayLogInfo{
				Name:      name,
				SizeBytes: info.Size(),
				Modified:  info.ModTime().UTC(),
				Events:    nil,
			})
		}
		sort.Slice(logs, func(i, j int) bool {
			return logs[i].Modified.After(logs[j].Modified)
		})
	}
	// If err != nil (e.g. directory missing) we silently return an empty list.

	_ = json.NewEncoder(w).Encode(replayLogsResponse{Logs: logs})
}

// replayRunInput is the JSON body for POST /api/v1/replay/run.
type replayRunInput struct {
	LogName string `json:"log_name"`
	EndSeq  *int   `json:"end_seq,omitempty"`
}

// replayRunResponse is the response shape for POST /api/v1/replay/run.
type replayRunResponse struct {
	Checksum       string         `json:"checksum"`
	EventsReplayed int            `json:"events_replayed"`
	DurationMs     int            `json:"duration_ms"`
	FinalState     map[string]any `json:"final_state"`
}

// ReplayRunHandler is a stub that returns a plausible "replay finished"
// response so the UI flow can be developed before the real backtester is
// wired in. The checksum is a fresh random hex string so consecutive calls
// look distinct.
func (h *Handlers) ReplayRunHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}

	// We don't validate the body strictly; we just decode it so that an
	// obviously malformed payload still parses cleanly. The decoded values
	// are intentionally unused until the real backtester is wired in.
	var in replayRunInput
	if r.Body != nil {
		defer r.Body.Close()
		_ = json.NewDecoder(r.Body).Decode(&in)
	}

	out := replayRunResponse{
		Checksum:       randomHex(16),
		EventsReplayed: 0,
		DurationMs:     0,
		FinalState: map[string]any{
			"note": "replay execution not wired yet",
		},
	}
	_ = json.NewEncoder(w).Encode(out)
}

// randomHex returns 2*n hex characters of crypto-random bytes.
func randomHex(n int) string {
	buf := make([]byte, n)
	_, err := rand.Read(buf)
	if err != nil {
		// crypto/rand should never fail on a sane system; fall back to a
		// deterministic value rather than panic.
		return strings.Repeat("0", n*2)
	}
	return hex.EncodeToString(buf)
}
