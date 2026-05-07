// services/llm-gateway/internal/env.go — env getter helper
package gateway

import "os"

func _osGetenv(name string) string {
	return os.Getenv(name)
}
