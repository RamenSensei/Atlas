package api

import (
	"net/http"
	"strconv"
	"strings"
	"time"

	pb "github.com/atlas-mars/control-plane/internal/pb/atlas/v1"
)

const maxRecentActivity = 500

func (h *Handlers) recordOrderActivity(orderIDHex string, clientID string, report *pb.ExecutionReport) {
	if report == nil {
		return
	}

	fills := fillsFromReport(report)
	if len(fills) == 0 && report.GetExecType() != pb.ExecType_EXEC_TYPE_REJECTED {
		return
	}

	displayID := orderIDHex
	if displayID == "" || displayID == "0" {
		displayID = clientID
	}

	h.activityMu.Lock()
	defer h.activityMu.Unlock()

	for i := range fills {
		if fills[i].TakerID == "" {
			fills[i].TakerID = displayID
		}
	}
	if len(fills) > 0 {
		h.recentFills = prependFills(h.recentFills, fills)
	}

	if report.GetExecType() == pb.ExecType_EXEC_TYPE_REJECTED {
		h.recentRejections = prependRejection(h.recentRejections, riskRejection{
			TS:      reportTime(report),
			OrderID: displayID,
			RuleID:  rejectRuleID(report.GetRejectReason()),
			Reason:  rejectReasonText(report.GetRejectReason()),
		})
	}
}

func (h *Handlers) snapshotRecentFills(limit int) []fillJSON {
	h.activityMu.Lock()
	defer h.activityMu.Unlock()
	limit = clampLimit(limit, len(h.recentFills))
	out := make([]fillJSON, limit)
	copy(out, h.recentFills[:limit])
	return out
}

func (h *Handlers) snapshotRecentRejections(limit int) []riskRejection {
	h.activityMu.Lock()
	defer h.activityMu.Unlock()
	limit = clampLimit(limit, len(h.recentRejections))
	out := make([]riskRejection, limit)
	copy(out, h.recentRejections[:limit])
	return out
}

func prependFills(existing []fillJSON, incoming []fillJSON) []fillJSON {
	out := make([]fillJSON, 0, min(maxRecentActivity, len(existing)+len(incoming)))
	for i := len(incoming) - 1; i >= 0 && len(out) < maxRecentActivity; i-- {
		out = append(out, incoming[i])
	}
	for _, item := range existing {
		if len(out) >= maxRecentActivity {
			break
		}
		out = append(out, item)
	}
	return out
}

func prependRejection(existing []riskRejection, incoming riskRejection) []riskRejection {
	out := make([]riskRejection, 0, min(maxRecentActivity, len(existing)+1))
	out = append(out, incoming)
	for _, item := range existing {
		if len(out) >= maxRecentActivity {
			break
		}
		out = append(out, item)
	}
	return out
}

func reportTime(report *pb.ExecutionReport) time.Time {
	ts := report.GetTs()
	if ts.GetNanos() == 0 {
		return time.Now().UTC()
	}
	return time.Unix(0, ts.GetNanos()).UTC()
}

func rejectRuleID(reason pb.RejectReason) string {
	switch reason {
	case pb.RejectReason_REJECT_REASON_INVALID_TICK_SIZE:
		return "tick_size"
	case pb.RejectReason_REJECT_REASON_QTY_TOO_SMALL:
		return "min_qty"
	case pb.RejectReason_REJECT_REASON_QTY_TOO_LARGE:
		return "max_qty"
	case pb.RejectReason_REJECT_REASON_PRICE_OUT_OF_BAND:
		return "price_band"
	case pb.RejectReason_REJECT_REASON_OVER_MAX_NOTIONAL:
		return "max_notional"
	case pb.RejectReason_REJECT_REASON_OVER_MAX_POSITION:
		return "max_position"
	case pb.RejectReason_REJECT_REASON_DAILY_LOSS_EXCEEDED:
		return "daily_loss"
	case pb.RejectReason_REJECT_REASON_KILL_SWITCH_ACTIVE:
		return "kill_switch"
	case pb.RejectReason_REJECT_REASON_POST_ONLY_WOULD_CROSS:
		return "post_only_cross"
	case pb.RejectReason_REJECT_REASON_SELF_TRADE_PREVENTED:
		return "self_trade_prevention"
	case pb.RejectReason_REJECT_REASON_UNKNOWN_SYMBOL:
		return "unknown_symbol"
	case pb.RejectReason_REJECT_REASON_DUPLICATE_CLIENT_ORDER_ID:
		return "duplicate_client_order_id"
	case pb.RejectReason_REJECT_REASON_INTERNAL_ERROR:
		return "internal_error"
	default:
		return "unspecified"
	}
}

func rejectReasonText(reason pb.RejectReason) string {
	raw := strings.TrimPrefix(reason.String(), "REJECT_REASON_")
	if raw == "" || raw == "UNSPECIFIED" {
		return "Order rejected by pre-trade risk"
	}
	return strings.ToLower(raw)
}

func limitFromQuery(r *http.Request, defaultLimit int) int {
	raw := r.URL.Query().Get("limit")
	if raw == "" {
		return defaultLimit
	}
	n, err := strconv.Atoi(raw)
	if err != nil {
		return defaultLimit
	}
	if n < 0 {
		return 0
	}
	if n > maxRecentActivity {
		return maxRecentActivity
	}
	return n
}

func clampLimit(limit int, available int) int {
	if limit < 0 {
		return 0
	}
	if limit > available {
		return available
	}
	return limit
}
