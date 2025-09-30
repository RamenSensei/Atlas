//! Cross-implementation equivalence tests.
//!
//! All [`OrderBook`] backends must produce the same `best_bid`, `best_ask`,
//! `snapshot`, and `checksum` when fed the same [`BookUpdate`] sequence.

use book_core::{ArrayTickBook, BTreeBook, BookUpdate, HashHeapBook, OrderBook};
use core_types::{Price, Qty, Side};

fn make_workload() -> Vec<BookUpdate> {
    vec![
        BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(10),
        },
        BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(50),
            qty: Qty::new(20),
        },
        BookUpdate::Set {
            side: Side::Sell,
            price: Price::new(200),
            qty: Qty::new(5),
        },
        BookUpdate::Set {
            side: Side::Sell,
            price: Price::new(250),
            qty: Qty::new(15),
        },
        BookUpdate::Add {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(5), // 100 -> 15
        },
        BookUpdate::Reduce {
            side: Side::Sell,
            price: Price::new(200),
            qty: Qty::new(3), // 5 -> 2
        },
        BookUpdate::Delete {
            side: Side::Buy,
            price: Price::new(50),
        },
    ]
}

#[test]
fn three_impls_produce_same_state() {
    let workload = make_workload();

    let mut a = BTreeBook::new();
    let mut b = ArrayTickBook::new(Price::zero(), Price::new(1000), Price::new(1));
    let mut c = HashHeapBook::new();

    for u in &workload {
        a.apply_update(u.clone()).unwrap();
        b.apply_update(u.clone()).unwrap();
        c.apply_update(u.clone()).unwrap();
    }

    assert_eq!(a.best_bid(), b.best_bid(), "BTree vs ArrayTick best_bid");
    assert_eq!(a.best_bid(), c.best_bid(), "BTree vs HashHeap best_bid");

    assert_eq!(a.best_ask(), b.best_ask(), "BTree vs ArrayTick best_ask");
    assert_eq!(a.best_ask(), c.best_ask(), "BTree vs HashHeap best_ask");

    assert_eq!(a.bid_level_count(), b.bid_level_count());
    assert_eq!(a.bid_level_count(), c.bid_level_count());
    assert_eq!(a.ask_level_count(), b.ask_level_count());
    assert_eq!(a.ask_level_count(), c.ask_level_count());

    let sa = a.snapshot(10);
    let sb = b.snapshot(10);
    let sc = c.snapshot(10);
    assert_eq!(sa, sb, "BTree vs ArrayTick snapshot");
    assert_eq!(sa, sc, "BTree vs HashHeap snapshot");

    let ka = a.checksum();
    let kb = b.checksum();
    let kc = c.checksum();
    assert_eq!(ka, kb, "BTree vs ArrayTick checksum");
    assert_eq!(ka, kc, "BTree vs HashHeap checksum");
}

#[test]
fn empty_book_consistency() {
    let a = BTreeBook::new();
    let b = ArrayTickBook::new(Price::zero(), Price::new(100), Price::new(1));
    let c = HashHeapBook::new();
    assert_eq!(a.best_bid(), None);
    assert_eq!(b.best_bid(), None);
    assert_eq!(c.best_bid(), None);
    assert_eq!(a.snapshot(10), b.snapshot(10));
    assert_eq!(a.snapshot(10), c.snapshot(10));
}

#[test]
fn deterministic_replay() {
    let workload = make_workload();

    let mut a1 = BTreeBook::new();
    let mut a2 = BTreeBook::new();
    for u in &workload {
        a1.apply_update(u.clone()).unwrap();
        a2.apply_update(u.clone()).unwrap();
    }
    assert_eq!(a1.checksum(), a2.checksum());
    assert_eq!(a1.snapshot(50), a2.snapshot(50));
}
