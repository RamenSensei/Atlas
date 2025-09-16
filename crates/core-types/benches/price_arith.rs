//! Criterion micro-benchmarks for `Price` arithmetic and conversions.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use core_types::{Price, Qty, scale::Scale};

fn bench_price_new(c: &mut Criterion) {
    c.bench_function("price_new", |b| {
        b.iter(|| {
            let p = Price::new(black_box(12_345));
            black_box(p)
        });
    });
}

fn bench_price_add(c: &mut Criterion) {
    let a = Price::new(1_000_000);
    let b = Price::new(2_000_000);
    c.bench_function("price_add", |bn| {
        bn.iter(|| {
            let r = black_box(a) + black_box(b);
            black_box(r)
        });
    });
}

fn bench_price_sub(c: &mut Criterion) {
    let a = Price::new(3_000_000);
    let b = Price::new(1_000_000);
    c.bench_function("price_sub", |bn| {
        bn.iter(|| {
            let r = black_box(a) - black_box(b);
            black_box(r)
        });
    });
}

fn bench_price_cmp(c: &mut Criterion) {
    let a = Price::new(1_000_000);
    let b = Price::new(2_000_000);
    c.bench_function("price_cmp", |bn| {
        bn.iter(|| {
            black_box(black_box(a).cmp(&black_box(b)))
        });
    });
}

fn bench_price_from_decimal(c: &mut Criterion) {
    c.bench_function("price_from_decimal", |b| {
        b.iter(|| {
            Price::from_decimal(black_box("50000.12345678"), Scale::new(8)).unwrap()
        });
    });
}

fn bench_price_to_decimal(c: &mut Criterion) {
    let p = Price::new(5_000_012_345_678);
    c.bench_function("price_to_decimal", |b| {
        b.iter(|| black_box(p).to_decimal(Scale::new(8)));
    });
}

fn bench_qty_add(c: &mut Criterion) {
    let a = Qty::new(1_000);
    let b = Qty::new(2_000);
    c.bench_function("qty_add", |bn| {
        bn.iter(|| black_box(a) + black_box(b));
    });
}

fn bench_price_vec_sum(c: &mut Criterion) {
    let prices: Vec<Price> = (1..=1024_i64).map(Price::new).collect();
    c.bench_function("price_vec_sum_1024", |bn| {
        bn.iter(|| {
            let s = black_box(&prices)
                .iter()
                .copied()
                .fold(Price::zero(), |acc, p| acc + p);
            black_box(s)
        });
    });
}

criterion_group!(
    benches,
    bench_price_new,
    bench_price_add,
    bench_price_sub,
    bench_price_cmp,
    bench_price_from_decimal,
    bench_price_to_decimal,
    bench_qty_add,
    bench_price_vec_sum,
);
criterion_main!(benches);
