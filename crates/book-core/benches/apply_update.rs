//! Order book write-path benchmarks across all three backends.

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use book_core::{ArrayTickBook, BTreeBook, BookUpdate, HashHeapBook, OrderBook};
use core_types::{Price, Qty, Side};

/// Generates a deterministic sequence of `BookUpdate`s.
fn make_random_updates(n: usize, seed: u64) -> Vec<BookUpdate> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    (0..n)
        .map(|_| {
            let side = if rng.gen_bool(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            let price = Price::new(rng.gen_range(100..=200));
            let qty = Qty::new(rng.gen_range(1..=100));
            // 80% Set, 10% Reduce, 10% Delete.
            let r: f32 = rng.gen();
            if r < 0.8 {
                BookUpdate::Set { side, price, qty }
            } else if r < 0.9 {
                BookUpdate::Reduce { side, price, qty }
            } else {
                BookUpdate::Delete { side, price }
            }
        })
        .collect()
}

fn bench_apply_btree(c: &mut Criterion) {
    let updates = make_random_updates(1000, 42);
    c.bench_function("apply_update/btree/1000", |b| {
        b.iter(|| {
            let mut book = BTreeBook::new();
            for u in &updates {
                let _ = book.apply_update(black_box(u.clone()));
            }
            black_box(book.best_bid());
        });
    });
}

fn bench_apply_array(c: &mut Criterion) {
    let updates = make_random_updates(1000, 42);
    c.bench_function("apply_update/array_tick/1000", |b| {
        b.iter(|| {
            let mut book =
                ArrayTickBook::new(Price::zero(), Price::new(1000), Price::new(1));
            for u in &updates {
                let _ = book.apply_update(black_box(u.clone()));
            }
            black_box(book.best_bid());
        });
    });
}

fn bench_apply_hash_heap(c: &mut Criterion) {
    let updates = make_random_updates(1000, 42);
    c.bench_function("apply_update/hash_heap/1000", |b| {
        b.iter(|| {
            let mut book = HashHeapBook::new();
            for u in &updates {
                let _ = book.apply_update(black_box(u.clone()));
            }
            black_box(book.best_bid());
        });
    });
}

fn bench_apply_comparison(c: &mut Criterion) {
    let mut group = c.benchmark_group("apply_update_compare");
    for n in [100, 1000, 10_000] {
        let updates = make_random_updates(n, 42);

        group.bench_with_input(BenchmarkId::new("btree", n), &updates, |b, ups| {
            b.iter(|| {
                let mut book = BTreeBook::new();
                for u in ups {
                    let _ = book.apply_update(u.clone());
                }
            });
        });

        group.bench_with_input(BenchmarkId::new("array_tick", n), &updates, |b, ups| {
            b.iter(|| {
                let mut book =
                    ArrayTickBook::new(Price::zero(), Price::new(1000), Price::new(1));
                for u in ups {
                    let _ = book.apply_update(u.clone());
                }
            });
        });

        group.bench_with_input(BenchmarkId::new("hash_heap", n), &updates, |b, ups| {
            b.iter(|| {
                let mut book = HashHeapBook::new();
                for u in ups {
                    let _ = book.apply_update(u.clone());
                }
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_apply_btree,
    bench_apply_array,
    bench_apply_hash_heap,
    bench_apply_comparison,
);
criterion_main!(benches);
