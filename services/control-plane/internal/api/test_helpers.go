// Test helpers exported from the api package for use in cmd/server tests.
//
// These helpers are intentionally separated from production code paths so
// it is obvious at the call site that they are test-only conveniences.

package api

// SetReplayDirForTest overrides the package-level replay directory and
// returns the previous value so callers can restore it with defer.
//
// Not for production use; exists only so tests in sibling packages can
// reach the unexported `replayDir` variable.
func SetReplayDirForTest(dir string) string {
	prev := replayDir
	replayDir = dir
	return prev
}
