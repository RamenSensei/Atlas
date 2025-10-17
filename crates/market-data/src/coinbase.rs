//! Coinbase Exchange WebSocket level2 feed adapter.
//!
//! Connects to `wss://ws-feed.exchange.coinbase.com`, subscribes to a
//! level2 (or `level2_batch`) channel, decodes `snapshot` and `l2update`
//! messages into [`MarketEvent`]s, and handles heartbeat timeouts and
//! exponential-backoff reconnect.

use std::time::Duration;

use async_trait::async_trait;
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::time::{timeout, Instant};
use tokio_tungstenite::{
    connect_async,
    tungstenite::Message,
    MaybeTlsStream, WebSocketStream,
};
use tracing::{debug, info, warn};

use book_core::BookUpdate;
use core_types::{Price, Qty, Side, Symbol, Timestamp};

use crate::error::MarketDataError;
use crate::event::{MarketEvent, MarketEventKind, VenueId};
use crate::source::MarketDataSource;

/// Coinbase Exchange public WebSocket endpoint.
pub const COINBASE_WS_URL: &str = "wss://ws-feed.exchange.coinbase.com";

/// Maximum time without any incoming message before the connection is
/// considered stale.
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(30);

/// Initial reconnect backoff.
pub const INITIAL_BACKOFF: Duration = Duration::from_secs(1);

/// Maximum reconnect backoff.
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// Configuration for [`CoinbaseSource`].
#[derive(Debug, Clone)]
pub struct CoinbaseConfig {
    /// Product ids to subscribe to (e.g. `["BTC-USD", "ETH-USD"]`).
    pub product_ids: Vec<String>,
    /// Channel name. `level2_batch` is grouped at 50 ms intervals;
    /// `level2` is unbatched.
    pub channel: String,
    /// Whether to also subscribe to the `heartbeat` channel.
    pub subscribe_heartbeat: bool,
    /// WebSocket endpoint URL (override for tests/mock servers).
    pub url: String,
}

impl Default for CoinbaseConfig {
    fn default() -> Self {
        Self {
            product_ids: vec!["BTC-USD".to_string()],
            channel: "level2_batch".to_string(),
            subscribe_heartbeat: true,
            url: COINBASE_WS_URL.to_string(),
        }
    }
}

/// Client subscription message.
#[derive(Debug, Serialize)]
struct SubscribeMsg<'a> {
    #[serde(rename = "type")]
    msg_type: &'a str,
    product_ids: &'a [String],
    channels: Vec<&'a str>,
}

/// Server-pushed message variants (tagged union on the `type` field).
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(dead_code)]
enum CoinbaseMessage {
    /// Subscription acknowledgement.
    Subscriptions {},
    /// Full book snapshot.
    Snapshot {
        product_id: String,
        bids: Vec<[String; 2]>,
        asks: Vec<[String; 2]>,
    },
    /// Incremental level2 update.
    L2update {
        product_id: String,
        /// Entries of the form `[side, price, size]`.
        changes: Vec<[String; 3]>,
        #[serde(default)]
        time: Option<String>,
    },
    /// Heartbeat.
    Heartbeat {
        #[serde(default)]
        product_id: Option<String>,
        #[serde(default)]
        last_trade_id: Option<u64>,
        #[serde(default)]
        time: Option<String>,
    },
    /// Ticker (received as a side effect of level2 subscriptions).
    Ticker {
        product_id: String,
        #[serde(default)]
        time: Option<String>,
    },
    /// Error response.
    Error {
        message: String,
        #[serde(default)]
        reason: Option<String>,
    },
}

/// Coinbase Exchange WebSocket market data source.
///
/// # Examples
///
/// ```no_run
/// use market_data::{CoinbaseSource, MarketDataSource, coinbase::CoinbaseConfig};
/// # async fn run() -> anyhow::Result<()> {
/// let cfg = CoinbaseConfig::default();
/// let mut src = CoinbaseSource::connect(cfg).await?;
/// while let Some(ev) = src.next_event().await {
///     match ev {
///         Ok(e) => println!("{:?}", e),
///         Err(e) => eprintln!("error: {}", e),
///     }
/// }
/// # Ok(()) }
/// ```
pub struct CoinbaseSource {
    cfg: CoinbaseConfig,
    ws: Option<WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>>,
    /// Local receive-order counter used in place of a venue sequence number
    /// (Coinbase level2 does not expose one).
    local_seq: u64,
    /// Timestamp of the most recently received message.
    last_msg_at: Instant,
    /// Current reconnect backoff value.
    backoff: Duration,
    /// Buffer of decoded events not yet returned to the caller.
    pending: std::collections::VecDeque<MarketEvent>,
}

impl CoinbaseSource {
    /// Connects and subscribes. Callers should wrap in their own retry
    /// strategy if persistent connections are required.
    pub async fn connect(cfg: CoinbaseConfig) -> Result<Self, MarketDataError> {
        let mut s = Self {
            cfg,
            ws: None,
            local_seq: 0,
            last_msg_at: Instant::now(),
            backoff: INITIAL_BACKOFF,
            pending: std::collections::VecDeque::new(),
        };
        s.dial_and_subscribe().await?;
        Ok(s)
    }

    /// Establishes the WebSocket connection and sends the subscribe frame.
    async fn dial_and_subscribe(&mut self) -> Result<(), MarketDataError> {
        info!(url = %self.cfg.url, products = ?self.cfg.product_ids, "connecting to Coinbase WS");
        let (ws_stream, response) =
            connect_async(&self.cfg.url)
                .await
                .map_err(|e| MarketDataError::Connection(e.to_string()))?;
        debug!(status = ?response.status(), "WS handshake response");

        let mut ws_stream = ws_stream;

        let mut channels = vec![self.cfg.channel.as_str()];
        if self.cfg.subscribe_heartbeat {
            channels.push("heartbeat");
        }
        let sub = SubscribeMsg {
            msg_type: "subscribe",
            product_ids: &self.cfg.product_ids,
            channels,
        };
        let json = serde_json::to_string(&sub)
            .map_err(|e| MarketDataError::Protocol(format!("serialize subscribe: {e}")))?;
        ws_stream
            .send(Message::Text(json.into()))
            .await
            .map_err(|e| MarketDataError::Connection(format!("send subscribe: {e}")))?;

        self.ws = Some(ws_stream);
        self.last_msg_at = Instant::now();
        self.backoff = INITIAL_BACKOFF;
        Ok(())
    }

    /// Decodes a single text frame into zero or more `MarketEvent`s placed
    /// on the `pending` queue.
    fn handle_text(&mut self, text: &str) -> Result<(), MarketDataError> {
        let msg: CoinbaseMessage = serde_json::from_str(text)?;
        match msg {
            CoinbaseMessage::Subscriptions {} => {
                info!("Coinbase subscription confirmed");
            }
            CoinbaseMessage::Snapshot {
                product_id,
                bids,
                asks,
            } => {
                let symbol = Symbol::new(&product_id)
                    .map_err(|e| MarketDataError::Protocol(format!("bad symbol: {e}")))?;

                let parsed_bids = parse_levels(&bids)?;
                let parsed_asks = parse_levels(&asks)?;

                let event = self.make_event(
                    symbol,
                    MarketEventKind::Book(BookUpdate::Snapshot {
                        bids: parsed_bids,
                        asks: parsed_asks,
                    }),
                );
                self.pending.push_back(event);
            }
            CoinbaseMessage::L2update {
                product_id,
                changes,
                ..
            } => {
                let symbol = Symbol::new(&product_id)
                    .map_err(|e| MarketDataError::Protocol(format!("bad symbol: {e}")))?;
                for change in changes {
                    let [side_str, price_str, size_str] = change;
                    let side = match side_str.as_str() {
                        "buy" => Side::Buy,
                        "sell" => Side::Sell,
                        s => {
                            return Err(MarketDataError::Protocol(format!(
                                "unknown side: {s}"
                            )))
                        }
                    };
                    let price = Price::from_decimal(&price_str, core_types::Scale::new(8))
                        .map_err(|e| {
                            MarketDataError::Protocol(format!("price parse: {e}"))
                        })?;
                    let qty = Qty::from_decimal(&size_str, core_types::Scale::new(8))
                        .map_err(|e| MarketDataError::Protocol(format!("qty parse: {e}")))?;

                    // Coinbase: qty=0 means delete the level.
                    let bu = if qty.is_zero() {
                        BookUpdate::Delete { side, price }
                    } else {
                        BookUpdate::Set { side, price, qty }
                    };
                    let event = self.make_event(symbol, MarketEventKind::Book(bu));
                    self.pending.push_back(event);
                }
            }
            CoinbaseMessage::Heartbeat { product_id, .. } => {
                debug!(?product_id, "heartbeat");
            }
            CoinbaseMessage::Ticker { .. } => {
                debug!("ticker (ignored)");
            }
            CoinbaseMessage::Error { message, reason } => {
                warn!(%message, ?reason, "Coinbase error");
                return Err(MarketDataError::Protocol(format!(
                    "coinbase error: {message}"
                )));
            }
        }
        Ok(())
    }

    /// Builds a `MarketEvent` and assigns it the next local sequence.
    fn make_event(&mut self, symbol: Symbol, kind: MarketEventKind) -> MarketEvent {
        self.local_seq += 1;
        let now = Timestamp::now();
        MarketEvent {
            symbol,
            seq: self.local_seq,
            venue_ts: now, // TODO: parse the `time` field once available.
            local_ts: now,
            venue: VenueId::Coinbase,
            kind,
        }
    }

    /// Reads from the socket and returns the next decoded event, reconnecting
    /// on disconnect.
    async fn pull_next_internal(
        &mut self,
    ) -> Option<Result<MarketEvent, MarketDataError>> {
        loop {
            if let Some(ev) = self.pending.pop_front() {
                return Some(Ok(ev));
            }

            let ws = match self.ws.as_mut() {
                Some(w) => w,
                None => {
                    if let Err(e) = self.reconnect().await {
                        return Some(Err(e));
                    }
                    continue;
                }
            };

            let msg = match timeout(HEARTBEAT_TIMEOUT, ws.next()).await {
                Ok(Some(Ok(m))) => m,
                Ok(Some(Err(e))) => {
                    warn!(error = %e, "WS error, will reconnect");
                    self.ws = None;
                    return Some(Err(MarketDataError::Connection(e.to_string())));
                }
                Ok(None) => {
                    info!("WS stream closed by server, reconnecting");
                    self.ws = None;
                    continue;
                }
                Err(_) => {
                    return Some(Err(MarketDataError::HeartbeatTimeout(HEARTBEAT_TIMEOUT)));
                }
            };

            self.last_msg_at = Instant::now();

            match msg {
                Message::Text(text) => {
                    if let Err(e) = self.handle_text(&text) {
                        return Some(Err(e));
                    }
                }
                Message::Ping(payload) => {
                    let _ = ws.send(Message::Pong(payload)).await;
                }
                Message::Pong(_) | Message::Frame(_) => {}
                Message::Binary(_) => {
                    warn!("unexpected binary frame from Coinbase");
                }
                Message::Close(frame) => {
                    info!(?frame, "received close frame");
                    self.ws = None;
                    continue;
                }
            }
        }
    }

    /// Reconnects with exponential backoff.
    async fn reconnect(&mut self) -> Result<(), MarketDataError> {
        info!(backoff = ?self.backoff, "reconnecting after backoff");
        tokio::time::sleep(self.backoff).await;
        self.backoff = std::cmp::min(self.backoff * 2, MAX_BACKOFF);

        self.dial_and_subscribe().await?;
        Ok(())
    }
}

#[async_trait]
impl MarketDataSource for CoinbaseSource {
    async fn next_event(&mut self) -> Option<Result<MarketEvent, MarketDataError>> {
        self.pull_next_internal().await
    }

    fn venue(&self) -> VenueId {
        VenueId::Coinbase
    }
}

/// Parses an array of `[price, qty]` decimal-string pairs.
fn parse_levels(arr: &[[String; 2]]) -> Result<Vec<(Price, Qty)>, MarketDataError> {
    arr.iter()
        .map(|[p, q]| {
            let price = Price::from_decimal(p, core_types::Scale::new(8))
                .map_err(|e| MarketDataError::Protocol(format!("price: {e}")))?;
            let qty = Qty::from_decimal(q, core_types::Scale::new(8))
                .map_err(|e| MarketDataError::Protocol(format!("qty: {e}")))?;
            Ok((price, qty))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_snapshot_levels() {
        let arr = vec![
            ["50000.10".to_string(), "1.5".to_string()],
            ["50001.20".to_string(), "0.5".to_string()],
        ];
        let levels = parse_levels(&arr).unwrap();
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[0].0.raw(), 5_000_010_000_000);
        assert_eq!(levels[0].1.raw(), 150_000_000);
    }

    #[test]
    fn parse_l2update_message() {
        let json = r#"{
            "type": "l2update",
            "product_id": "BTC-USD",
            "changes": [["buy", "50000.10", "0.5"], ["sell", "50100.20", "0.0"]]
        }"#;
        let msg: CoinbaseMessage = serde_json::from_str(json).unwrap();
        match msg {
            CoinbaseMessage::L2update {
                product_id, changes, ..
            } => {
                assert_eq!(product_id, "BTC-USD");
                assert_eq!(changes.len(), 2);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn parse_snapshot_message() {
        let json = r#"{
            "type": "snapshot",
            "product_id": "BTC-USD",
            "bids": [["50000.00", "1.0"]],
            "asks": [["50100.00", "2.0"]]
        }"#;
        let msg: CoinbaseMessage = serde_json::from_str(json).unwrap();
        assert!(matches!(msg, CoinbaseMessage::Snapshot { .. }));
    }

    #[test]
    fn parse_subscriptions_message() {
        let json = r#"{"type":"subscriptions","channels":[]}"#;
        let _msg: CoinbaseMessage = serde_json::from_str(json).unwrap();
    }

    #[test]
    fn parse_heartbeat_message() {
        let json = r#"{"type":"heartbeat","sequence":12345,"last_trade_id":99,"product_id":"BTC-USD","time":"2024-01-01T00:00:00Z"}"#;
        let _msg: CoinbaseMessage = serde_json::from_str(json).unwrap();
    }
}
