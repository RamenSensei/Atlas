//! End-to-end equivalence between direct execution and event-log replay.
//!
//! 1. Direct path: feed orders straight into `ReplayDriver::Deterministic`.
//! 2. Persisted path: write to event log, reopen, replay into a fresh driver.
//! 3. Compare `stats()` byte-for-byte.

use book_core::OrderBook;
use core_types::{
    ClientOrderId, OrderId, OrderType, Price, Qty, Side, Symbol, TimeInForce, Timestamp,
};
use matching_engine::Order;
use replay_engine::{
    DomainEvent, EventEnvelope, EventLog, FileEventLog, MemoryEventLog, ReplayDriver, ReplayMode,
};
use risk_engine::{rules::MaxOrderQty, RiskEngine};

fn sym() -> Symbol {
    Symbol::new("BTC-USD").unwrap()
}

fn fresh_driver() -> ReplayDriver {
    let mut risk = RiskEngine::new();
    risk.register(Box::new(MaxOrderQty {
        max_qty: Qty::new(1000),
    }))
    .unwrap();
    ReplayDriver::new(sym(), risk, ReplayMode::Deterministic)
}

fn gen_events(n: u64) -> Vec<EventEnvelope> {
    use rand::{Rng, SeedableRng};
    let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(7);
    (1..=n)
        .map(|i| {
            let side = if rng.gen_bool(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            let price = 95 + (rng.gen_range(0..11) as i64);
            let qty = 1 + (rng.gen_range(0..20) as i64);
            EventEnvelope::root(
                i,
                Timestamp::from_nanos(i as i64 * 1_000_000),
                DomainEvent::OrderPlaced(Box::new(Order::new(
                    OrderId::from_raw(i),
                    ClientOrderId::new(&format!("c{i}")).unwrap(),
                    sym(),
                    side,
                    OrderType::Limit,
                    TimeInForce::Gtc,
                    Price::new(price),
                    Qty::new(qty),
                    Timestamp::from_nanos(i as i64 * 1_000_000),
                ))),
            )
        })
        .collect()
}

#[test]
fn replay_through_memory_log_matches_direct() {
    let events = gen_events(500);

    // Path A: run directly.
    let mut a = fresh_driver();
    a.run(&events).unwrap();
    let stats_a = a.stats();

    // Path B: through MemoryEventLog.
    let mut log = MemoryEventLog::new();
    for e in &events {
        log.append(e).unwrap();
    }
    let loaded = log.read_all().unwrap();
    let mut b = fresh_driver();
    b.run(&loaded).unwrap();
    let stats_b = b.stats();

    assert_eq!(stats_a, stats_b, "memory replay diverged");
}

#[test]
fn replay_through_file_log_matches_direct() {
    let events = gen_events(300);

    // Path A.
    let mut a = fresh_driver();
    a.run(&events).unwrap();
    let stats_a = a.stats();

    // Path B: write FileEventLog → close → reopen → read all → replay.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("e2e.log");
    {
        let mut log = FileEventLog::open(&path).unwrap();
        for e in &events {
            log.append(e).unwrap();
        }
        log.sync().unwrap();
    }
    let log = FileEventLog::open(&path).unwrap();
    let loaded = log.read_all().unwrap();
    let mut b = fresh_driver();
    b.run(&loaded).unwrap();
    let stats_b = b.stats();

    assert_eq!(stats_a, stats_b, "file replay diverged");
}

#[test]
fn replay_two_runs_produce_identical_checksums() {
    let events = gen_events(1000);

    let mut a = fresh_driver();
    a.run(&events).unwrap();
    let mut b = fresh_driver();
    b.run(&events).unwrap();

    assert_eq!(
        a.book.checksum(),
        b.book.checksum(),
        "book checksums must be identical"
    );
    assert_eq!(a.stats().fills, b.stats().fills);
    assert_eq!(a.stats().rejected, b.stats().rejected);
}

#[test]
fn replay_with_market_ticks_interleaved() {
    use book_core::BookUpdate;
    use market_data::{MarketEvent, MarketEventKind, VenueId};

    // MarketTick updates only the external book view and ctx.markets; it
    // does not seed the matching engine. To get a fill we must place a
    // sell via OrderPlaced first.
    let mut events: Vec<EventEnvelope> = Vec::new();
    let mut seq = 0u64;
    let push = |evs: &mut Vec<EventEnvelope>, seq: &mut u64, e: DomainEvent| {
        *seq += 1;
        evs.push(EventEnvelope::root(
            *seq,
            Timestamp::from_nanos(*seq as i64 * 1_000_000),
            e,
        ));
    };

    // 1. MarketTick — exercises the driver's MarketEvent handling.
    push(
        &mut events,
        &mut seq,
        DomainEvent::MarketTick(Box::new(MarketEvent {
            symbol: sym(),
            seq: 1,
            venue_ts: Timestamp::zero(),
            local_ts: Timestamp::zero(),
            venue: VenueId::Synthetic,
            kind: MarketEventKind::Book(BookUpdate::Set {
                side: Side::Sell,
                price: Price::new(100),
                qty: Qty::new(5),
            }),
        })),
    );

    // 2. Maker sell into the matching engine.
    push(
        &mut events,
        &mut seq,
        DomainEvent::OrderPlaced(Box::new(Order::new(
            OrderId::from_raw(1),
            ClientOrderId::new("maker").unwrap(),
            sym(),
            Side::Sell,
            OrderType::Limit,
            TimeInForce::Gtc,
            Price::new(100),
            Qty::new(5),
            Timestamp::from_nanos(2_000_000),
        ))),
    );

    // 3. Buy @ 100 → should cross the maker.
    push(
        &mut events,
        &mut seq,
        DomainEvent::OrderPlaced(Box::new(Order::new(
            OrderId::from_raw(2),
            ClientOrderId::new("taker").unwrap(),
            sym(),
            Side::Buy,
            OrderType::Limit,
            TimeInForce::Gtc,
            Price::new(100),
            Qty::new(5),
            Timestamp::from_nanos(3_000_000),
        ))),
    );

    let mut a = fresh_driver();
    a.run(&events).unwrap();
    let mut b = fresh_driver();
    b.run(&events).unwrap();

    assert_eq!(a.stats(), b.stats());
    assert_eq!(a.stats().fills, 1, "expected 1 fill from maker+taker pair");
}
