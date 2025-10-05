//! Order book read-path (`best_bid` / `best_ask`) benchmarks.

use criterion::{black_box, criterion_group, criterion_main, Criterion};

use book_core::{ArrayTickBook, BTreeBook, BookUpdate, HashHeapBook, OrderBook};
use core_types::{Price, Qty, Side};

/// Pre-fills both sides with 100 levels each.
fn fill_book(b: &mut dyn OrderBook) {
    for i in 1..=100 {
        let _ = b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(i),
            qty: Qty::new(10),
        });
        let _ = b.apply_update(BookUpdate::Set {
            side: Side::Sell,
            price: Price::new(200 + i),
            qty: Qty::new(10),
        });
    }
}

fn bench_best_bid_btree(c: &mut Criterion) {
    let mut book = BTreeBook::new();
    fill_book(&mut book);
    c.bench_function("best_bid/btree", |b| {
        b.iter(|| black_box(book.best_bid()))
    });
}

fn bench_best_bid_array(c: &mut Criterion) {
    let mut book = ArrayTickBook::new(Price::zero(), Price::new(1000), Price::new(1));
    fill_book(&mut book);
    c.bench_function("best_bid/array_tick", |b| {
        b.iter(|| black_box(book.best_bid()))
    });
}

fn bench_best_bid_hash_heap(c: &mut Criterion) {
    let mut book = HashHeapBook::new();
    fill_book(&mut book);
    c.bench_function("best_bid/hash_heap", |b| {
        b.iter(|| black_box(book.best_bid()))
    });
}

criterion_group!(
    benches,
    bench_best_bid_btree,
    bench_best_bid_array,
    bench_best_bid_hash_heap,
);
criterion_main!(benches);
