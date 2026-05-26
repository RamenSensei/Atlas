// =============================================================================
// services/order-gateway/src/service.rs — ControlPlane gRPC service
// -----------------------------------------------------------------------------
// Implements the tonic-generated `ControlPlane` trait, routing every RPC into
// `EngineState`.
//
// RPCs:
//   PlaceOrder        evaluate risk -> engine.place_order -> publish fills / book
//   CancelOrder       engine.cancel(order_id)
//   SubscribeBook     stream backed by a tokio broadcast::Receiver
//   SubscribeFills    stream backed by a tokio broadcast::Receiver
//   ToggleKillSwitch  flips `ctx.kill_switch_on`
//   HealthCheck       returns build / version info
//
// `tokio_stream::wrappers::BroadcastStream` adapts a `broadcast::Receiver`
// into the `Stream` required by tonic; we map its `Lagged` error to a tonic
// `Status::resource_exhausted`.
// =============================================================================

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures::Stream;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tonic::{Request, Response, Status};
use tracing::{debug, info};

use atlas_pb::v1 as pb;
use atlas_pb::v1::control_plane_server::ControlPlane;
use book_core::OrderBook;
use core_types::{ClientOrderId, OrderType, Side, Symbol, TimeInForce, Timestamp};
use matching_engine::Order;
use risk_engine::Decision;

use crate::state::EngineState;

// =============================================================================
// ControlPlaneSvc — gRPC service implementation
// =============================================================================

/// gRPC implementation of the Atlas-MARS ControlPlane service.
pub struct ControlPlaneSvc {
    state: Arc<EngineState>,
}

impl ControlPlaneSvc {
    /// Constructs a service bound to `state`.
    pub fn new(state: Arc<EngineState>) -> Self {
        Self { state }
    }
}

// =============================================================================
// Helper: adapt a broadcast::Receiver into a tonic stream
// =============================================================================

fn broadcast_to_stream<T>(
    rx: broadcast::Receiver<T>,
) -> Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>
where
    T: Clone + Send + 'static,
{
    use futures::stream::StreamExt;
    let s = BroadcastStream::new(rx).map(|r| match r {
        Ok(v) => Ok(v),
        Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(n)) => Err(
            Status::resource_exhausted(format!("stream lagged by {n} messages")),
        ),
    });
    Box::pin(s)
}

// =============================================================================
// Trait implementation
// =============================================================================

#[tonic::async_trait]
impl ControlPlane for ControlPlaneSvc {
    // ─── PlaceOrder ──────────────────────────────────────────────────────────

    async fn place_order(
        &self,
        req: Request<pb::PlaceOrderRequest>,
    ) -> Result<Response<pb::PlaceOrderResponse>, Status> {
        // Measure end-to-end latency. Use `Instant` here; the metric records seconds.
        let started = std::time::Instant::now();
        let r = req.into_inner();

        // proto -> domain types
        let client_id: ClientOrderId = r
            .client_id
            .ok_or_else(|| Status::invalid_argument("client_id missing"))?
            .try_into()
            .map_err(|e| Status::invalid_argument(format!("client_id: {e}")))?;

        let symbol: Symbol = r
            .symbol
            .ok_or_else(|| Status::invalid_argument("symbol missing"))?
            .try_into()
            .map_err(|e| Status::invalid_argument(format!("symbol: {e}")))?;

        if symbol != self.state.symbol {
            return Err(Status::invalid_argument(format!(
                "this gateway only serves {}",
                self.state.symbol
            )));
        }

        let side = pb::Side::try_from(r.side)
            .map_err(|_| Status::invalid_argument("bad side"))
            .and_then(|s| Side::try_from(s).map_err(|e| Status::invalid_argument(e.to_string())))?;
        let order_type = pb::OrderType::try_from(r.order_type)
            .map_err(|_| Status::invalid_argument("bad order_type"))
            .and_then(|t| {
                OrderType::try_from(t).map_err(|e| Status::invalid_argument(e.to_string()))
            })?;
        let tif = pb::TimeInForce::try_from(r.tif)
            .map_err(|_| Status::invalid_argument("bad tif"))
            .and_then(|t| {
                TimeInForce::try_from(t).map_err(|e| Status::invalid_argument(e.to_string()))
            })?;

        let price = r
            .price
            .ok_or_else(|| Status::invalid_argument("price missing"))?
            .try_into()
            .map_err(|e: atlas_pb::ConvertError| Status::invalid_argument(e.to_string()))?;
        let qty = r
            .qty
            .ok_or_else(|| Status::invalid_argument("qty missing"))?
            .try_into()
            .map_err(|e: atlas_pb::ConvertError| Status::invalid_argument(e.to_string()))?;

        let order_id = self.state.next_order_id();
        let now = Timestamp::now();
        let order = Order::new(
            order_id, client_id, symbol, side, order_type, tif, price, qty, now,
        );

        let side_label = match side {
            Side::Buy => "buy",
            Side::Sell => "sell",
        };
        let sym_label = symbol.as_str().to_string();
        observability::metrics::ORDERS_PLACED_TOTAL
            .with_label_values(&[&sym_label, side_label])
            .inc();

        // Risk evaluation.
        let decision = {
            let ctx = self.state.ctx.lock();
            let risk = self.state.risk.lock();
            risk.evaluate(&ctx, &order)
        };

        if let Decision::Rejected(reject) = decision {
            let (reject_reason, rule_id) = match &reject {
                risk_engine::RiskCheckResult::Rejected {
                    reason, rule_id, ..
                } => (Some(*reason), *rule_id),
                _ => (None, "Unknown"),
            };
            let reason = reject_reason.unwrap_or(core_types::RejectReason::InternalError);

            let reason_label = format!("{:?}", reason);
            observability::metrics::ORDERS_REJECTED_TOTAL
                .with_label_values(&[rule_id, &reason_label])
                .inc();

            let er =
                matching_engine::ExecutionReport::rejected(order_id, symbol, side, reason, now);

            if let Some(w) = &self.state.audit_writer {
                let _ = w.send_event(persistence::AuditEvent {
                    event_seq: order_id.raw(),
                    event_type: persistence::traits::AuditEventType::OrderRejected,
                    occurred_at: now,
                    order_id,
                    client_id: Some(client_id),
                    symbol: Some(symbol),
                    side: Some(side),
                    payload: serde_json::json!({
                        "rule_id": rule_id,
                        "reason": reason_label,
                    }),
                });
            }

            let _ = self.state.exec_tx.send(er.clone());
            return Ok(Response::new(pb::PlaceOrderResponse {
                order_id: Some(order_id.into()),
                initial_report: Some(er.into()),
            }));
        }

        // Match.
        let fx = {
            let mut engine = self.state.engine.lock();
            engine
                .place_order(order.clone())
                .map_err(|e| Status::internal(format!("engine error: {e}")))?
        };

        // Apply side effects: update ctx positions, book, and publish events.
        {
            let mut ctx = self.state.ctx.lock();
            for f in &fx.fills {
                ctx.apply_fill(f.symbol, f.taker_side, f.price, f.qty);
            }
        }
        {
            let mut book = self.state.book.lock();
            for u in fx.book_updates {
                let _ = book.apply_update(u);
            }
        }

        observability::metrics::FILLS_PER_ORDER
            .with_label_values(&[&sym_label])
            .observe(fx.fills.len() as f64);

        for f in &fx.fills {
            observability::metrics::FILLS_TOTAL
                .with_label_values(&[&sym_label])
                .inc();
            let _ = self.state.fill_tx.send(*f);
            if let Some(w) = &self.state.fill_writer {
                let _ = w.send(persistence::FillRecord::from(*f));
            }
        }
        for er in &fx.reports {
            let _ = self.state.exec_tx.send(er.clone());
        }

        // Audit: one place event plus per-fill metadata.
        if let Some(w) = &self.state.audit_writer {
            let _ = w.send_event(persistence::AuditEvent {
                event_seq: order_id.raw(),
                event_type: persistence::traits::AuditEventType::OrderPlaced,
                occurred_at: now,
                order_id,
                client_id: Some(client_id),
                symbol: Some(symbol),
                side: Some(side),
                payload: serde_json::json!({
                    "price_raw": price.raw(),
                    "qty_raw": qty.raw(),
                    "fills": fx.fills.len(),
                }),
            });
        }

        // Publish a book snapshot and update best bid/ask gauges.
        let snap = self.state.book_snapshot();
        if let Some(b) = snap.bids.first() {
            observability::metrics::BOOK_BEST_BID
                .with_label_values(&[&sym_label])
                .set(b.price.raw());
        }
        if let Some(a) = snap.asks.first() {
            observability::metrics::BOOK_BEST_ASK
                .with_label_values(&[&sym_label])
                .set(a.price.raw());
        }
        observability::metrics::BOOK_LEVEL_COUNT
            .with_label_values(&[&sym_label, "bid"])
            .set(snap.bids.len() as i64);
        observability::metrics::BOOK_LEVEL_COUNT
            .with_label_values(&[&sym_label, "ask"])
            .set(snap.asks.len() as i64);
        let _ = self.state.book_tx.send(snap);

        // Return the latest report for the submitted order. The first report
        // is only the accepted ack; a crossing order has a later fill/partial
        // report that better reflects the outcome needed by HTTP/UI callers.
        let initial = fx
            .reports
            .iter()
            .rev()
            .find(|report| report.order_id == order_id)
            .cloned()
            .ok_or_else(|| Status::internal("matching produced no execution report"))?;

        let elapsed = started.elapsed().as_secs_f64();
        observability::metrics::ORDER_LATENCY_SECONDS
            .with_label_values(&[&sym_label])
            .observe(elapsed);

        debug!(
            ?order_id,
            elapsed_us = elapsed * 1e6,
            "place_order completed"
        );
        Ok(Response::new(pb::PlaceOrderResponse {
            order_id: Some(order_id.into()),
            initial_report: Some(initial.into()),
        }))
    }

    // ─── CancelOrder ────────────────────────────────────────────────────────

    async fn cancel_order(
        &self,
        req: Request<pb::CancelOrderRequest>,
    ) -> Result<Response<pb::CancelOrderResponse>, Status> {
        let r = req.into_inner();
        let order_id = r
            .order_id
            .ok_or_else(|| Status::invalid_argument("order_id missing"))?
            .into();

        let fx = {
            let mut engine = self.state.engine.lock();
            engine.cancel(order_id, Timestamp::now())
        };

        let fx = fx.map_err(|e| Status::not_found(e.to_string()))?;

        // Apply BookUpdates.
        {
            let mut book = self.state.book.lock();
            for u in fx.book_updates {
                let _ = book.apply_update(u);
            }
        }
        for er in &fx.reports {
            let _ = self.state.exec_tx.send(er.clone());
        }
        let _ = self.state.book_tx.send(self.state.book_snapshot());

        let sym_label = self.state.symbol.as_str().to_string();
        observability::metrics::ORDERS_CANCELED_TOTAL
            .with_label_values(&[&sym_label])
            .inc();
        if let Some(w) = &self.state.audit_writer {
            let _ = w.send_event(persistence::AuditEvent {
                event_seq: order_id.raw(),
                event_type: persistence::traits::AuditEventType::OrderCanceled,
                occurred_at: Timestamp::now(),
                order_id,
                client_id: None,
                symbol: Some(self.state.symbol),
                side: None,
                payload: serde_json::json!({}),
            });
        }

        let report = fx
            .reports
            .into_iter()
            .next()
            .ok_or_else(|| Status::internal("cancel produced no report"))?;

        Ok(Response::new(pb::CancelOrderResponse {
            report: Some(report.into()),
        }))
    }

    // ─── SubscribeBook ──────────────────────────────────────────────────────

    type SubscribeBookStream = Pin<Box<dyn Stream<Item = Result<pb::BookSnapshot, Status>> + Send>>;

    async fn subscribe_book(
        &self,
        req: Request<pb::SubscribeBookRequest>,
    ) -> Result<Response<Self::SubscribeBookStream>, Status> {
        let _ = req.into_inner();
        let rx = self.state.book_tx.subscribe();

        // Prepend an initial snapshot before forwarding broadcast deltas.
        let init = self.state.book_snapshot();
        let symbol = self.state.symbol;
        let state = self.state.clone();

        let upstream = broadcast_to_stream(rx);
        let init_msg = book_snapshot_to_pb(&init, symbol);

        use futures::stream::StreamExt;
        let stream = futures::stream::once(async move { Ok(init_msg) })
            .chain(upstream.map(move |r| r.map(|s| book_snapshot_to_pb(&s, state.symbol))));
        Ok(Response::new(Box::pin(stream) as Self::SubscribeBookStream))
    }

    // ─── SubscribeFills ─────────────────────────────────────────────────────

    type SubscribeFillsStream = Pin<Box<dyn Stream<Item = Result<pb::Fill, Status>> + Send>>;

    async fn subscribe_fills(
        &self,
        _req: Request<pb::SubscribeFillsRequest>,
    ) -> Result<Response<Self::SubscribeFillsStream>, Status> {
        let rx = self.state.fill_tx.subscribe();
        let upstream = broadcast_to_stream(rx);
        use futures::stream::StreamExt;
        let stream = upstream.map(|r| r.map(pb::Fill::from));
        Ok(Response::new(Box::pin(stream) as Self::SubscribeFillsStream))
    }

    // ─── GetOrder ────────────────────────────────────────────────────────────

    async fn get_order(
        &self,
        req: Request<pb::GetOrderRequest>,
    ) -> Result<Response<pb::GetOrderResponse>, Status> {
        let r = req.into_inner();
        let order_id = r
            .order_id
            .ok_or_else(|| Status::invalid_argument("order_id missing"))?
            .into();
        let engine = self.state.engine.lock();
        let order = engine
            .get_order(order_id)
            .ok_or_else(|| Status::not_found("order not found"))?
            .clone();
        Ok(Response::new(pb::GetOrderResponse {
            order: Some(order.into()),
        }))
    }

    // ─── ToggleKillSwitch ───────────────────────────────────────────────────

    async fn toggle_kill_switch(
        &self,
        req: Request<pb::ToggleKillSwitchRequest>,
    ) -> Result<Response<pb::ToggleKillSwitchResponse>, Status> {
        let r = req.into_inner();
        let current = {
            let mut ctx = self.state.ctx.lock();
            ctx.kill_switch_on = r.on;
            ctx.kill_switch_on
        };
        info!(on = r.on, actor = %r.actor, "kill switch toggled");

        observability::metrics::KILL_SWITCH_ACTIVE.reset();
        observability::metrics::KILL_SWITCH_ACTIVE
            .with_label_values(&[&r.actor])
            .set(if current { 1 } else { 0 });

        if let Some(w) = &self.state.audit_writer {
            let _ = w.send_kill_switch(current, r.actor.clone(), None);
        }

        Ok(Response::new(pb::ToggleKillSwitchResponse { current }))
    }

    // ─── HealthCheck ────────────────────────────────────────────────────────

    async fn health_check(
        &self,
        _req: Request<pb::HealthCheckRequest>,
    ) -> Result<Response<pb::HealthCheckResponse>, Status> {
        Ok(Response::new(pb::HealthCheckResponse {
            status: "ok".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }))
    }
}

// =============================================================================
// Helper: book_core::BookSnapshot -> pb::BookSnapshot
// =============================================================================

fn book_snapshot_to_pb(snap: &book_core::BookSnapshot, symbol: Symbol) -> pb::BookSnapshot {
    pb::BookSnapshot {
        symbol: Some(symbol.into()),
        bids: snap
            .bids
            .iter()
            .map(|l| pb::Level {
                price: Some(l.price.into()),
                qty: Some(l.qty.into()),
            })
            .collect(),
        asks: snap
            .asks
            .iter()
            .map(|l| pb::Level {
                price: Some(l.price.into()),
                qty: Some(l.qty.into()),
            })
            .collect(),
        seq: 0, // populated in a later phase
        ts: Some(Timestamp::now().into()),
    }
}

// Suppresses unused-warning for the helper retained for future heartbeats.
#[allow(dead_code)]
fn _heartbeat_placeholder() -> Duration {
    Duration::from_secs(5)
}
