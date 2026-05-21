// Package api implements the REST surface of the control plane.
//
// Trading routes (existing):
//
//	GET    /healthz                       control-plane + gateway + ai-gateway health
//	POST   /api/v1/orders                 place order (JSON -> gRPC PlaceOrder)
//	DELETE /api/v1/orders/{id}            cancel order
//	POST   /api/v1/kill-switch            toggle the kill switch
//	GET    /api/v1/book/snapshot          latest book snapshot (first stream frame)
//
// Aggregator routes (proxy or direct):
//
//	*      /api/v1/{amm,web3,games,copilot,rag}/...  proxy -> ai-gateway
//	GET    /api/v1/system/info            health + service inventory
//	GET    /api/v1/replay/logs            list event-log files
//	POST   /api/v1/replay/run             trigger a replay (stub)
//	GET    /api/v1/metrics/summary        normalized metrics for the UI
//	GET    /api/v1/risk/rules             list of pre-trade rules
//	GET    /api/v1/risk/recent_rejections recent rule violations

package api

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"strconv"
	"strings"
	"time"

	pb "github.com/atlas-mars/control-plane/internal/pb/atlas/v1"

	"github.com/atlas-mars/control-plane/internal/gateway"
	"github.com/atlas-mars/control-plane/internal/proxy"
)

// Handlers carries dependencies shared by HTTP handlers.
//
// GW can be nil when the order-gateway is unreachable; trading endpoints
// then return 503 while AI / Web3 / committee endpoints remain available.
type Handlers struct {
	GW         *gateway.Client
	AI         *proxy.AIGateway
	Version    string
	MetricsURL string
}

// HealthHandler reports the health of the control plane, the upstream
// order-gateway, and the ai-gateway.
func (h *Handlers) HealthHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	resp := map[string]any{"control_plane": "ok"}

	if h.GW != nil {
		ctx, cancel := withTimeout(r.Context(), 2*time.Second)
		gwResp, err := h.GW.HealthCheck(ctx)
		cancel()
		if err != nil {
			resp["gateway"] = "unreachable"
			resp["gateway_error"] = err.Error()
		} else {
			resp["gateway"] = gwResp.Status
			resp["gateway_version"] = gwResp.Version
		}
	} else {
		resp["gateway"] = "disabled"
	}

	if h.AI != nil {
		ctx, cancel := withTimeout(r.Context(), 2*time.Second)
		status, _, err := h.AI.Proxy(ctx, http.MethodGet, "/healthz", nil)
		cancel()
		if err != nil || status >= 500 {
			resp["ai_gateway"] = "unreachable"
		} else {
			resp["ai_gateway"] = "ok"
		}
	} else {
		resp["ai_gateway"] = "disabled"
	}

	_ = json.NewEncoder(w).Encode(resp)
}

// PlaceOrder

// PlaceOrderInput is the JSON request body for placing an order.
type PlaceOrderInput struct {
	ClientID    string `json:"client_id"`
	Symbol      string `json:"symbol"`
	Side        string `json:"side"`         // "buy" | "sell"
	OrderType   string `json:"order_type"`   // "limit" | "market" | ...
	TimeInForce string `json:"time_in_force"` // "gtc" | "ioc" | ...
	Price       string `json:"price"`        // decimal string
	Qty         string `json:"qty"`
}

// PlaceOrderOutput is the JSON response body for placing an order.
type PlaceOrderOutput struct {
	OrderIDHex string `json:"order_id_hex"`
	ExecType   string `json:"exec_type"`
	Remaining  string `json:"remaining"`
}

// PlaceOrderHandler accepts JSON, builds a PlaceOrderRequest, and forwards to the gateway.
func (h *Handlers) PlaceOrderHandler(w http.ResponseWriter, r *http.Request) {
	if h.GW == nil {
		http.Error(w, "order-gateway unavailable", http.StatusServiceUnavailable)
		return
	}
	body, _ := io.ReadAll(r.Body)
	defer r.Body.Close()
	var in PlaceOrderInput
	if err := json.Unmarshal(body, &in); err != nil {
		http.Error(w, fmt.Sprintf("bad json: %v", err), http.StatusBadRequest)
		return
	}

	side, ok := parseSide(in.Side)
	if !ok {
		http.Error(w, "bad side", http.StatusBadRequest)
		return
	}
	ot, ok := parseOrderType(in.OrderType)
	if !ok {
		http.Error(w, "bad order_type", http.StatusBadRequest)
		return
	}
	tif, ok := parseTif(in.TimeInForce)
	if !ok {
		http.Error(w, "bad time_in_force", http.StatusBadRequest)
		return
	}

	req := &pb.PlaceOrderRequest{
		ClientId:  &pb.ClientOrderId{Value: in.ClientID},
		Symbol:    &pb.Symbol{Value: in.Symbol},
		Side:      side,
		OrderType: ot,
		Tif:       tif,
		Price:     &pb.Price{Value: in.Price},
		Qty:       &pb.Qty{Value: in.Qty},
	}

	ctx, cancel := withTimeout(r.Context(), 5*time.Second)
	defer cancel()
	resp, err := h.GW.PlaceOrder(ctx, req)
	if err != nil {
		slog.Error("PlaceOrder failed", "error", err)
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}

	out := PlaceOrderOutput{
		OrderIDHex: strconv.FormatUint(resp.OrderId.GetRaw(), 16),
		ExecType:   resp.InitialReport.ExecType.String(),
		Remaining:  resp.InitialReport.GetRemaining().GetValue(),
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(out)
}

// CancelOrder

// CancelOrderHandler cancels the order identified by /api/v1/orders/{hex_id}.
func (h *Handlers) CancelOrderHandler(w http.ResponseWriter, r *http.Request) {
	if h.GW == nil {
		http.Error(w, "order-gateway unavailable", http.StatusServiceUnavailable)
		return
	}
	idPart := strings.TrimPrefix(r.URL.Path, "/api/v1/orders/")
	if idPart == "" {
		http.Error(w, "missing order id", http.StatusBadRequest)
		return
	}
	raw, err := strconv.ParseUint(idPart, 16, 64)
	if err != nil {
		http.Error(w, "bad order id (hex required)", http.StatusBadRequest)
		return
	}

	req := &pb.CancelOrderRequest{
		OrderId: &pb.OrderId{Raw: raw},
	}
	ctx, cancel := withTimeout(r.Context(), 5*time.Second)
	defer cancel()
	resp, err := h.GW.CancelOrder(ctx, req)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]string{
		"exec_type": resp.Report.ExecType.String(),
	})
}

// KillSwitch

// KillSwitchInput is the JSON request body for toggling the kill switch.
type KillSwitchInput struct {
	On    bool   `json:"on"`
	Actor string `json:"actor"`
}

// KillSwitchHandler toggles the kill switch.
func (h *Handlers) KillSwitchHandler(w http.ResponseWriter, r *http.Request) {
	if h.GW == nil {
		http.Error(w, "order-gateway unavailable", http.StatusServiceUnavailable)
		return
	}
	var in KillSwitchInput
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		http.Error(w, fmt.Sprintf("bad json: %v", err), http.StatusBadRequest)
		return
	}
	if in.Actor == "" {
		in.Actor = "anonymous"
	}
	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	resp, err := h.GW.ToggleKillSwitch(ctx, in.On, in.Actor)
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]bool{"current": resp.Current})
}

// Book snapshot (single shot)

// BookSnapshotHandler subscribes to the book stream and returns the first frame.
// This is a simplified one-shot endpoint and does not hold the connection open.
func (h *Handlers) BookSnapshotHandler(w http.ResponseWriter, r *http.Request) {
	if h.GW == nil {
		http.Error(w, "order-gateway unavailable", http.StatusServiceUnavailable)
		return
	}
	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	stream, err := h.GW.Stub().SubscribeBook(ctx, &pb.SubscribeBookRequest{
		Symbol: &pb.Symbol{Value: r.URL.Query().Get("symbol")},
		Depth:  uint32(50),
	})
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}
	snap, err := stream.Recv()
	if err != nil {
		http.Error(w, fmt.Sprintf("recv: %v", err), http.StatusBadGateway)
		return
	}
	// Flatten the snapshot to a JSON-friendly map.
	out := map[string]any{
		"symbol": snap.Symbol.GetValue(),
		"bids":   levelsToJSON(snap.Bids),
		"asks":   levelsToJSON(snap.Asks),
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(out)
}

// Helpers

func levelsToJSON(lvls []*pb.Level) []map[string]string {
	out := make([]map[string]string, 0, len(lvls))
	for _, l := range lvls {
		out = append(out, map[string]string{
			"price": l.GetPrice().GetValue(),
			"qty":   l.GetQty().GetValue(),
		})
	}
	return out
}

func parseSide(s string) (pb.Side, bool) {
	switch strings.ToLower(s) {
	case "buy":
		return pb.Side_SIDE_BUY, true
	case "sell":
		return pb.Side_SIDE_SELL, true
	}
	return pb.Side_SIDE_UNSPECIFIED, false
}

func parseOrderType(s string) (pb.OrderType, bool) {
	switch strings.ToLower(s) {
	case "limit":
		return pb.OrderType_ORDER_TYPE_LIMIT, true
	case "market":
		return pb.OrderType_ORDER_TYPE_MARKET, true
	case "ioc":
		return pb.OrderType_ORDER_TYPE_IOC, true
	case "fok":
		return pb.OrderType_ORDER_TYPE_FOK, true
	case "post_only", "post-only":
		return pb.OrderType_ORDER_TYPE_POST_ONLY, true
	}
	return pb.OrderType_ORDER_TYPE_UNSPECIFIED, false
}

func parseTif(s string) (pb.TimeInForce, bool) {
	switch strings.ToLower(s) {
	case "gtc", "":
		return pb.TimeInForce_TIME_IN_FORCE_GTC, true
	case "day":
		return pb.TimeInForce_TIME_IN_FORCE_DAY, true
	case "ioc":
		return pb.TimeInForce_TIME_IN_FORCE_IOC, true
	case "fok":
		return pb.TimeInForce_TIME_IN_FORCE_FOK, true
	}
	return pb.TimeInForce_TIME_IN_FORCE_UNSPECIFIED, false
}

// withTimeout derives a context with the given deadline from parent.
func withTimeout(parent context.Context, d time.Duration) (context.Context, context.CancelFunc) {
	return context.WithTimeout(parent, d)
}
