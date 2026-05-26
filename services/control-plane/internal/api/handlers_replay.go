// Replay / backtest endpoints.
//
// The control plane is responsible for listing available replay logs on the
// local disk and for running a deterministic local-file replay summary. The
// full Rust backtester owns domain-level event interpretation; this HTTP
// surface validates the selected log, computes a stable checksum, and returns
// bounded metadata so the UI is tied to the real local replay corpus.

package api

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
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

// ReplayRunHandler validates a requested local replay log and returns a
// deterministic checksum plus basic replay metadata.
func (h *Handlers) ReplayRunHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "method not allowed", "method")
		return
	}

	var in replayRunInput
	if r.Body == nil {
		writeJSONError(w, http.StatusBadRequest, "missing json body", "bad_request")
		return
	}
	defer r.Body.Close()
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		writeJSONError(w, http.StatusBadRequest, fmt.Sprintf("bad json: %v", err), "bad_request")
		return
	}
	if in.EndSeq != nil && *in.EndSeq < 0 {
		writeJSONError(w, http.StatusBadRequest, "end_seq must be non-negative", "bad_request")
		return
	}

	path, err := safeReplayPath(in.LogName)
	if err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error(), "bad_request")
		return
	}
	info, err := os.Stat(path)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			writeJSONError(w, http.StatusNotFound, "replay log not found", "not_found")
			return
		}
		writeJSONError(w, http.StatusInternalServerError, err.Error(), "internal_error")
		return
	}
	if info.IsDir() {
		writeJSONError(w, http.StatusBadRequest, "replay log must be a file", "bad_request")
		return
	}

	started := time.Now()
	checksum, estimatedEvents, sizeBytes, err := summarizeReplayFile(path)
	if err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error(), "internal_error")
		return
	}
	eventsReplayed := estimatedEvents
	truncated := false
	if in.EndSeq != nil && *in.EndSeq < eventsReplayed {
		eventsReplayed = *in.EndSeq
		truncated = true
	}

	out := replayRunResponse{
		Checksum:       checksum,
		EventsReplayed: eventsReplayed,
		DurationMs:     int(time.Since(started).Milliseconds()),
		FinalState: map[string]any{
			"log_name":           in.LogName,
			"size_bytes":         sizeBytes,
			"modified":           info.ModTime().UTC().Format(time.RFC3339Nano),
			"estimated_events":   estimatedEvents,
			"truncated":          truncated,
			"checksum_algorithm": "sha256",
			"source":             "local_file",
		},
	}
	_ = json.NewEncoder(w).Encode(out)
}

func safeReplayPath(logName string) (string, error) {
	name := strings.TrimSpace(logName)
	if name == "" {
		return "", errors.New("log_name is required")
	}
	if filepath.Base(name) != name || strings.Contains(name, "..") {
		return "", errors.New("log_name must be a file name in data/replay")
	}
	lower := strings.ToLower(name)
	if !(strings.HasSuffix(lower, ".bin") ||
		strings.HasSuffix(lower, ".parquet") ||
		strings.HasSuffix(lower, ".csv")) {
		return "", errors.New("unsupported replay log extension")
	}
	return filepath.Join(replayDir, name), nil
}

func summarizeReplayFile(path string) (string, int, int64, error) {
	f, err := os.Open(path)
	if err != nil {
		return "", 0, 0, err
	}
	defer f.Close()

	hash := sha256.New()
	buf := make([]byte, 1024*1024)
	var sizeBytes int64
	events := 0
	var lastByte byte
	seenAny := false
	seenNonWhitespace := false

	for {
		n, readErr := f.Read(buf)
		if n > 0 {
			chunk := buf[:n]
			if _, err := hash.Write(chunk); err != nil {
				return "", 0, 0, err
			}
			sizeBytes += int64(n)
			events += bytes.Count(chunk, []byte{'\n'})
			lastByte = chunk[n-1]
			seenAny = true
			if !seenNonWhitespace && len(bytes.TrimSpace(chunk)) > 0 {
				seenNonWhitespace = true
			}
		}
		if readErr == nil {
			continue
		}
		if errors.Is(readErr, io.EOF) {
			break
		}
		return "", 0, 0, readErr
	}
	if seenAny && lastByte != '\n' {
		events++
	}
	if !seenNonWhitespace {
		events = 0
	}
	return hex.EncodeToString(hash.Sum(nil)), events, sizeBytes, nil
}
