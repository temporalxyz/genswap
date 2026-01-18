use genswap::GenSwap;
use arc_swap::ArcSwap;
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Benchmark 1: Baseline Read Performance
/// Compare read latency with no contention across different access patterns
fn baseline_reads(c: &mut Criterion) {
    let mut group = c.benchmark_group("baseline_reads");

    let data = Arc::new(42u64);
    let arc_swap = ArcSwap::from(Arc::clone(&data));
    let gen_swap = Arc::new(GenSwap::new(42u64));
    let atomic_gen = AtomicU64::new(0);

    // Baseline: Arc::clone() - just cloning an Arc
    group.bench_function("arc_clone", |b| b.iter(|| black_box(Arc::clone(&data))));

    // Baseline: AtomicU64::load() - just an atomic load
    group.bench_function("atomic_load", |b| {
        b.iter(|| black_box(atomic_gen.load(Ordering::Acquire)))
    });

    // ArcSwap::load() - returns Guard (no refcount)
    group.bench_function("arcswap_load", |b| b.iter(|| black_box(arc_swap.load())));

    // ArcSwap::load_full() - returns Arc (refcount increment + decrement)
    group.bench_function("arcswap_load_full", |b| {
        b.iter(|| black_box(arc_swap.load_full()))
    });

    // CachedReader::get() with cache hit (generation matches)
    group.bench_function("cached_reader_hit", |b| {
        let mut reader = gen_swap.reader();
        b.iter(|| black_box(**reader.get()))
    });

    // CachedReader::get() with cache miss (new reader each time)
    group.bench_function("cached_reader_miss", |b| {
        b.iter(|| {
            let mut reader = gen_swap.reader();
            black_box(reader.get());
        })
    });

    // CachedReader::get() with cache miss due to updates
    group.bench_function("cached_reader_miss_with_updates", |b| {
        let mut reader = gen_swap.reader();
        let mut counter = 0u64;
        b.iter(|| {
            gen_swap.update(counter);
            counter += 1;
            black_box(**reader.get())
        })
    });

    group.finish();
}

/// Benchmark 2: Impact of Data Size
/// Test if refcount costs are constant regardless of data size
fn data_size_impact(c: &mut Criterion) {
    let mut group = c.benchmark_group("data_size_impact");

    for size in [8, 64, 1024, 10_000].iter() {
        let data_vec = vec![1u64; *size];

        // ArcSwap load_full
        let arc_swap = ArcSwap::from(Arc::new(data_vec.clone()));
        group.bench_with_input(
            BenchmarkId::new("arcswap_load_full", size),
            size,
            |b, _| b.iter(|| black_box(arc_swap.load_full())),
        );

        // CachedReader cache hit
        let gen_swap = Arc::new(GenSwap::new(data_vec.clone()));
        group.bench_with_input(BenchmarkId::new("cached_reader_hit", size), size, |b, _| {
            let mut reader = gen_swap.reader();
            b.iter(|| black_box(reader.get().len()))
        });
    }

    group.finish();
}

/// Benchmark 3: Update Frequency Impact
/// Measure how cache hit rate affects performance
fn update_frequency(c: &mut Criterion) {
    let mut group = c.benchmark_group("update_frequency");

    for update_every_n in [1, 10, 100, 1000, 10000].iter() {
        let gen_swap = Arc::new(GenSwap::new(0u64));

        group.bench_with_input(
            BenchmarkId::new("cached_reader", update_every_n),
            update_every_n,
            |b, &update_every_n| {
                let mut reader = gen_swap.reader();
                let mut counter = 0u64;
                b.iter(|| {
                    if counter % update_every_n == 0 {
                        gen_swap.update(counter);
                    }
                    counter += 1;
                    black_box(**reader.get())
                })
            },
        );

        group.bench_with_input(
            BenchmarkId::new("arcswap_load_full", update_every_n),
            update_every_n,
            |b, &update_every_n| {
                let arc_swap = ArcSwap::from(Arc::new(0u64));
                let mut counter = 0u64;
                b.iter(|| {
                    if counter % update_every_n == 0 {
                        arc_swap.store(Arc::new(counter));
                    }
                    counter += 1;
                    black_box(arc_swap.load_full())
                })
            },
        );
    }

    group.finish();
}

/// Benchmark 4: is_stale() check cost
fn stale_check(c: &mut Criterion) {
    let mut group = c.benchmark_group("stale_check");

    let gen_swap = Arc::new(GenSwap::new(42u64));
    let reader = gen_swap.reader();

    group.bench_function("is_stale", |b| b.iter(|| black_box(reader.is_stale())));

    group.finish();
}

/// Benchmark 5: RCU update performance
fn rcu_updates(c: &mut Criterion) {
    let mut group = c.benchmark_group("rcu_updates");

    // ArcSwap rcu
    let arc_swap = ArcSwap::from(Arc::new(0u64));
    group.bench_function("arcswap_rcu", |b| {
        b.iter(|| {
            arc_swap.rcu(|current| Arc::new(**current + 1));
        })
    });

    // GenSwap rcu
    let gen_swap = Arc::new(GenSwap::new(0u64));
    group.bench_function("generational_swap_rcu", |b| {
        b.iter(|| {
            gen_swap.rcu(|&n| n + 1);
        })
    });

    group.finish();
}

/// Benchmark 6: Reader creation cost
fn reader_creation(c: &mut Criterion) {
    let mut group = c.benchmark_group("reader_creation");

    let gen_swap = Arc::new(GenSwap::new(42u64));

    group.bench_function("create_reader", |b| b.iter(|| black_box(gen_swap.reader())));

    group.finish();
}

criterion_group!(
    benches,
    baseline_reads,
    data_size_impact,
    update_frequency,
    stale_check,
    rcu_updates,
    reader_creation
);
criterion_main!(benches);
