// Command atlasctl is the Atlas-MARS control-plane CLI.
//
// Usage:
//
//	atlasctl version
//	atlasctl health  [--addr=:9091]
//	atlasctl ping    [--addr=:9091]
//	atlasctl place   --side buy --price 100 --qty 5 [--type limit] [--cid auto]
//	atlasctl cancel  <hex_order_id>
//	atlasctl kill    on | off
//	atlasctl book    [--symbol BTC-USD]

package main

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"strings"
	"time"
)

var (
	version   = "dev"
	buildTime = "unknown"
)

func main() {
	if len(os.Args) < 2 {
		usage()
		os.Exit(1)
	}
	cmd := os.Args[1]
	args := os.Args[2:]

	switch cmd {
	case "version":
		fmt.Printf("atlasctl version %s (built %s)\n", version, buildTime)
	case "health":
		exitOnErr(cmdHealth(args))
	case "ping":
		exitOnErr(cmdPing(args))
	case "place":
		exitOnErr(cmdPlace(args))
	case "cancel":
		exitOnErr(cmdCancel(args))
	case "kill":
		exitOnErr(cmdKill(args))
	case "book":
		exitOnErr(cmdBook(args))
	case "help", "-h", "--help":
		usage()
	default:
		fmt.Fprintf(os.Stderr, "unknown command: %s\n\n", cmd)
		usage()
		os.Exit(1)
	}
}

func usage() {
	fmt.Println(`atlasctl - Atlas-MARS control plane CLI

Commands:
  version
  health [--addr=:9091]
  ping   [--addr=:9091]
  place  --side {buy|sell} --price <decimal> --qty <decimal>
         [--type limit|market|ioc|fok|post_only] [--tif gtc|day|ioc|fok]
         [--symbol BTC-USD] [--cid auto|<id>]
  cancel <hex_order_id>
  kill   {on|off} [--actor cli]
  book   [--symbol BTC-USD]`)
}

func exitOnErr(err error) {
	if err != nil {
		fmt.Fprintf(os.Stderr, "error: %v\n", err)
		os.Exit(1)
	}
}

// health / ping

func cmdHealth(args []string) error {
	fs := flag.NewFlagSet("health", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	_ = fs.Parse(args)
	return jsonGet(fmt.Sprintf("http://%s/healthz", *addr))
}

func cmdPing(args []string) error {
	fs := flag.NewFlagSet("ping", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	_ = fs.Parse(args)

	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, fmt.Sprintf("http://%s/healthz", *addr), nil)
	start := time.Now()
	resp, err := http.DefaultClient.Do(req)
	elapsed := time.Since(start)
	if err != nil {
		return fmt.Errorf("connect: %w", err)
	}
	resp.Body.Close()
	if resp.StatusCode == http.StatusOK {
		fmt.Printf("pong (%.2fms)\n", float64(elapsed.Microseconds())/1000.0)
		return nil
	}
	return fmt.Errorf("status=%d", resp.StatusCode)
}

// place

func cmdPlace(args []string) error {
	fs := flag.NewFlagSet("place", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	side := fs.String("side", "", "buy|sell")
	otype := fs.String("type", "limit", "order type")
	tif := fs.String("tif", "gtc", "time in force")
	price := fs.String("price", "", "limit price (decimal)")
	qty := fs.String("qty", "", "order qty (decimal)")
	symbol := fs.String("symbol", "BTC-USD", "trading pair")
	cid := fs.String("cid", "auto", "client order id; 'auto' to generate")
	_ = fs.Parse(args)

	if *side == "" || *qty == "" {
		return fmt.Errorf("--side and --qty are required")
	}
	if *cid == "auto" {
		*cid = autoClientID()
	}

	body := map[string]string{
		"client_id":     *cid,
		"symbol":        *symbol,
		"side":          strings.ToLower(*side),
		"order_type":    *otype,
		"time_in_force": *tif,
		"price":         *price,
		"qty":           *qty,
	}
	buf, _ := json.Marshal(body)

	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, http.MethodPost, fmt.Sprintf("http://%s/api/v1/orders", *addr), bytes.NewReader(buf))
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return fmt.Errorf("post: %w", err)
	}
	defer resp.Body.Close()
	bytes, _ := io.ReadAll(resp.Body)
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("status=%d body=%s", resp.StatusCode, string(bytes))
	}
	prettyJSON(bytes)
	return nil
}

// cancel

func cmdCancel(args []string) error {
	fs := flag.NewFlagSet("cancel", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	_ = fs.Parse(args)
	rest := fs.Args()
	if len(rest) < 1 {
		return fmt.Errorf("usage: atlasctl cancel <hex_order_id>")
	}
	hexID := rest[0]
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, http.MethodDelete, fmt.Sprintf("http://%s/api/v1/orders/%s", *addr, hexID), nil)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return fmt.Errorf("delete: %w", err)
	}
	defer resp.Body.Close()
	bytes, _ := io.ReadAll(resp.Body)
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("status=%d body=%s", resp.StatusCode, string(bytes))
	}
	prettyJSON(bytes)
	return nil
}

// kill

func cmdKill(args []string) error {
	fs := flag.NewFlagSet("kill", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	actor := fs.String("actor", "cli", "actor")
	_ = fs.Parse(args)
	rest := fs.Args()
	if len(rest) < 1 {
		return fmt.Errorf("usage: atlasctl kill {on|off}")
	}
	on := strings.ToLower(rest[0]) == "on"
	body, _ := json.Marshal(map[string]any{"on": on, "actor": *actor})
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, http.MethodPost, fmt.Sprintf("http://%s/api/v1/kill-switch", *addr), bytes.NewReader(body))
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return fmt.Errorf("post: %w", err)
	}
	defer resp.Body.Close()
	bytes, _ := io.ReadAll(resp.Body)
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("status=%d body=%s", resp.StatusCode, string(bytes))
	}
	prettyJSON(bytes)
	return nil
}

// book

func cmdBook(args []string) error {
	fs := flag.NewFlagSet("book", flag.ExitOnError)
	addr := fs.String("addr", "localhost:9091", "control-plane address")
	symbol := fs.String("symbol", "BTC-USD", "trading pair")
	_ = fs.Parse(args)
	u := fmt.Sprintf("http://%s/api/v1/book/snapshot?symbol=%s", *addr, url.QueryEscape(*symbol))
	return jsonGet(u)
}

// helpers

func jsonGet(u string) error {
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, u, nil)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return fmt.Errorf("get: %w", err)
	}
	defer resp.Body.Close()
	bytes, err := io.ReadAll(resp.Body)
	if err != nil {
		return err
	}
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("status=%d body=%s", resp.StatusCode, string(bytes))
	}
	prettyJSON(bytes)
	return nil
}

func prettyJSON(b []byte) {
	var v any
	if json.Unmarshal(b, &v) == nil {
		out, _ := json.MarshalIndent(v, "", "  ")
		fmt.Println(string(out))
		return
	}
	fmt.Println(string(b))
}

func autoClientID() string {
	buf := make([]byte, 8)
	_, _ = rand.Read(buf)
	return "cli-" + hex.EncodeToString(buf)
}
