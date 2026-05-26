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
	"math"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"

	pb "github.com/atlas-mars/control-plane/internal/pb/atlas/v1"

	"github.com/atlas-mars/control-plane/internal/gateway"
	"github.com/atlas-mars/control-plane/internal/proxy"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/status"
)

const defaultSymbol = "BTC-USD"

var supportedSymbols = map[string]struct{}{
	defaultSymbol: {},
}

var quantSupportedSymbols = []string{
	"BTC-USD",
	"ETH-USD",
	"SOL-USD",
	"XRP-USD",
	"DOGE-USD",
	"LINK-USD",
}

var quantSupportedSymbolSet = func() map[string]struct{} {
	out := make(map[string]struct{}, len(quantSupportedSymbols))
	for _, symbol := range quantSupportedSymbols {
		out[symbol] = struct{}{}
	}
	return out
}()

// Handlers carries dependencies shared by HTTP handlers.
//
// GW can be nil when the order-gateway is unreachable; trading endpoints
// then return 503 while AI / Web3 / committee endpoints remain available.
type Handlers struct {
	GW          *gateway.Client
	AI          *proxy.AIGateway
	Version     string
	GatewayAddr string
	MetricsURL  string

	activityMu       sync.Mutex
	recentFills      []fillJSON
	recentRejections []riskRejection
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
	ClientID      string       `json:"client_id"`
	ClientOrderID string       `json:"client_order_id"`
	Symbol        string       `json:"symbol"`
	Side          string       `json:"side"` // "buy" | "sell"
	Type          string       `json:"type"` // docs/UI shape
	OrderType     string       `json:"order_type"`
	TIF           string       `json:"tif"` // docs/UI shape
	TimeInForce   string       `json:"time_in_force"`
	Price         decimalInput `json:"price"`
	Qty           decimalInput `json:"qty"`
}

// PlaceOrderOutput is the JSON response body for placing an order.
type PlaceOrderOutput struct {
	OrderID string     `json:"order_id"`
	Status  string     `json:"status"`
	Fills   []fillJSON `json:"fills"`
	// Legacy fields retained so atlasctl and older integrations keep working.
	OrderIDHex string `json:"order_id_hex,omitempty"`
	ExecType   string `json:"exec_type,omitempty"`
	Remaining  string `json:"remaining,omitempty"`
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
	clientID := strings.TrimSpace(firstNonEmpty(in.ClientOrderID, in.ClientID))
	if clientID == "" {
		clientID = fmt.Sprintf("http-%d", time.Now().UnixNano())
	}
	if !validClientOrderID(clientID) {
		http.Error(w, "client_order_id length must be 1..=32", http.StatusBadRequest)
		return
	}
	if strings.TrimSpace(in.Symbol) == "" {
		http.Error(w, "missing symbol", http.StatusBadRequest)
		return
	}
	symbol := normalizeSymbol(in.Symbol)
	if !isSupportedSymbol(symbol) {
		http.Error(w, fmt.Sprintf("unsupported symbol: %s", symbol), http.StatusBadRequest)
		return
	}
	orderType := firstNonEmpty(in.Type, in.OrderType)
	tifValue := firstNonEmpty(in.TIF, in.TimeInForce)

	ot, ok := parseOrderType(orderType)
	if !ok {
		http.Error(w, "bad order_type", http.StatusBadRequest)
		return
	}
	tif, ok := parseTif(tifValue)
	if !ok {
		http.Error(w, "bad time_in_force", http.StatusBadRequest)
		return
	}
	qtyValue := in.Qty.String()
	if qtyValue == "" {
		http.Error(w, "qty required", http.StatusBadRequest)
		return
	}
	if !decimalGreaterThanZero(qtyValue) {
		http.Error(w, "qty must be positive", http.StatusBadRequest)
		return
	}
	priceValue := in.Price.String()
	if priceValue == "" {
		if ot != pb.OrderType_ORDER_TYPE_MARKET {
			http.Error(w, "price required", http.StatusBadRequest)
			return
		}
		priceValue = "0"
	} else if ot != pb.OrderType_ORDER_TYPE_MARKET && !decimalGreaterThanZero(priceValue) {
		http.Error(w, "price must be positive", http.StatusBadRequest)
		return
	}

	req := &pb.PlaceOrderRequest{
		ClientId:  &pb.ClientOrderId{Value: clientID},
		Symbol:    &pb.Symbol{Value: symbol},
		Side:      side,
		OrderType: ot,
		Tif:       tif,
		Price:     &pb.Price{Value: priceValue},
		Qty:       &pb.Qty{Value: qtyValue},
	}

	ctx, cancel := withTimeout(r.Context(), 5*time.Second)
	defer cancel()
	resp, err := h.GW.PlaceOrder(ctx, req)
	if err != nil {
		slog.Error("PlaceOrder failed", "error", err)
		if st, ok := status.FromError(err); ok && st.Code() == codes.InvalidArgument {
			http.Error(w, st.Message(), http.StatusBadRequest)
			return
		}
		http.Error(w, err.Error(), http.StatusBadGateway)
		return
	}

	orderIDHex := strconv.FormatUint(resp.OrderId.GetRaw(), 16)
	report := resp.InitialReport
	out := PlaceOrderOutput{
		OrderID:    orderIDHex,
		Status:     execStatus(report.GetExecType()),
		Fills:      fillsFromReport(report),
		OrderIDHex: strconv.FormatUint(resp.OrderId.GetRaw(), 16),
		ExecType:   report.GetExecType().String(),
		Remaining:  report.GetRemaining().GetValue(),
	}
	h.recordOrderActivity(out.OrderID, clientID, report)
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
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":        true,
		"order_id":  idPart,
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
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok": true,
		"kill_switch": map[string]any{
			"on":    resp.Current,
			"actor": in.Actor,
			"since": time.Now().UTC().Format(time.RFC3339Nano),
		},
		"current": resp.Current,
	})
}

// Book snapshot (single shot)

// BookSnapshotHandler subscribes to the book stream and returns the first frame.
// This is a simplified one-shot endpoint and does not hold the connection open.
func (h *Handlers) BookSnapshotHandler(w http.ResponseWriter, r *http.Request) {
	symbol := normalizeSymbol(r.URL.Query().Get("symbol"))
	if symbol == "" {
		symbol = defaultSymbol
	}
	if !isSupportedSymbol(symbol) {
		http.Error(w, fmt.Sprintf("unsupported symbol: %s", symbol), http.StatusBadRequest)
		return
	}
	depth := 50
	if rawDepth := strings.TrimSpace(r.URL.Query().Get("depth")); rawDepth != "" {
		parsed, err := strconv.Atoi(rawDepth)
		if err != nil || parsed <= 0 {
			http.Error(w, "bad depth", http.StatusBadRequest)
			return
		}
		depth = min(parsed, 200)
	}
	if h.GW == nil {
		http.Error(w, "order-gateway unavailable", http.StatusServiceUnavailable)
		return
	}
	ctx, cancel := withTimeout(r.Context(), 2*time.Second)
	defer cancel()
	stream, err := h.GW.Stub().SubscribeBook(ctx, &pb.SubscribeBookRequest{
		Symbol: &pb.Symbol{Value: symbol},
		Depth:  uint32(depth),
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
		"symbol": symbol,
		"ts":     timestampToRFC3339(snap.Ts),
		"bids":   levelsToJSON(snap.Bids),
		"asks":   levelsToJSON(snap.Asks),
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(out)
}

// Helpers

func levelsToJSON(lvls []*pb.Level) [][]float64 {
	out := make([][]float64, 0, len(lvls))
	for _, l := range lvls {
		out = append(out, []float64{
			decimalToFloat(l.GetPrice().GetValue()),
			decimalToFloat(l.GetQty().GetValue()),
		})
	}
	return out
}

type decimalInput string

func (d *decimalInput) UnmarshalJSON(data []byte) error {
	raw := strings.TrimSpace(string(data))
	if raw == "" || raw == "null" {
		*d = ""
		return nil
	}
	if strings.HasPrefix(raw, `"`) {
		var s string
		if err := json.Unmarshal(data, &s); err != nil {
			return err
		}
		*d = decimalInput(s)
		return nil
	}
	if _, err := strconv.ParseFloat(raw, 64); err != nil {
		return err
	}
	*d = decimalInput(raw)
	return nil
}

func (d decimalInput) String() string {
	return string(d)
}

type fillJSON struct {
	TS        string  `json:"ts"`
	Symbol    string  `json:"symbol,omitempty"`
	Price     float64 `json:"price"`
	Qty       float64 `json:"qty"`
	TakerSide string  `json:"taker_side,omitempty"`
	TakerID   string  `json:"taker_id,omitempty"`
	MakerID   string  `json:"maker_id,omitempty"`
}

func fillsFromReport(report *pb.ExecutionReport) []fillJSON {
	if report == nil {
		return []fillJSON{}
	}
	qty := report.GetLastFillQty().GetValue()
	price := report.GetLastFillPrice().GetValue()
	if qty == "" || qty == "0" || price == "" {
		return []fillJSON{}
	}
	return []fillJSON{{
		TS:        timestampToRFC3339(report.GetTs()),
		Symbol:    report.GetSymbol().GetValue(),
		Price:     decimalToFloat(price),
		Qty:       decimalToFloat(qty),
		TakerSide: sideToString(report.GetSide()),
	}}
}

func execStatus(execType pb.ExecType) string {
	s := strings.TrimPrefix(execType.String(), "EXEC_TYPE_")
	s = strings.ToLower(s)
	if s == "unspecified" || s == "" {
		return "unknown"
	}
	return s
}

func sideToString(side pb.Side) string {
	switch side {
	case pb.Side_SIDE_BUY:
		return "buy"
	case pb.Side_SIDE_SELL:
		return "sell"
	default:
		return ""
	}
}

func decimalToFloat(value string) float64 {
	f, err := strconv.ParseFloat(value, 64)
	if err != nil {
		return 0
	}
	return f
}

func timestampToRFC3339(ts *pb.Timestamp) string {
	nanos := ts.GetNanos()
	if nanos == 0 {
		return time.Now().UTC().Format(time.RFC3339Nano)
	}
	return time.Unix(0, nanos).UTC().Format(time.RFC3339Nano)
}

func firstNonEmpty(values ...string) string {
	for _, value := range values {
		if strings.TrimSpace(value) != "" {
			return value
		}
	}
	return ""
}

func decimalGreaterThanZero(value string) bool {
	parsed, err := strconv.ParseFloat(strings.TrimSpace(value), 64)
	return err == nil && !math.IsNaN(parsed) && !math.IsInf(parsed, 0) && parsed > 0
}

func validClientOrderID(value string) bool {
	n := len(strings.TrimSpace(value))
	return n >= 1 && n <= 32
}

func normalizeSymbol(value string) string {
	return strings.ToUpper(strings.TrimSpace(value))
}

func isSupportedSymbol(value string) bool {
	_, ok := supportedSymbols[normalizeSymbol(value)]
	return ok
}

func isSupportedQuantSymbol(value string) bool {
	_, ok := quantSupportedSymbolSet[normalizeSymbol(value)]
	return ok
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
