use genswap::GenSwap;
use arc_swap::ArcSwap;
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Benchmark concurrent read throughput with N reader threads
fn concurrent_read_throughput(c: &mut Criterion) {
    let mut group = c.benchmark_group("concurrent_read_throughput");

    for num_threads in [1, 2, 4, 8] {
        let operations_per_thread = 100_000;
        group.throughput(Throughput::Elements((num_threads * operations_per_thread) as u64));

        // ArcSwap load_full approach
        group.bench_with_input(
            BenchmarkId::new("arcswap_load_full", num_threads),
            &num_threads,
            |b, &num_threads| {
                b.iter_custom(|iters| {
                    let arc_swap = Arc::new(ArcSwap::from(Arc::new(42u64)));
                    let barrier = Arc::new(AtomicBool::new(false));

                    let handles: Vec<_> = (0..num_threads)
                        .map(|_| {
                            let arc_swap = Arc::clone(&arc_swap);
                            let barrier = Arc::clone(&barrier);
                            thread::spawn(move || {
                                // Wait for all threads to be ready
                                while !barrier.load(Ordering::Acquire) {
                                    thread::yield_now();
                                }

                                for _ in 0..iters {
                                    black_box(arc_swap.load_full());
                                }
                            })
                        })
                        .collect();

                    barrier.store(true, Ordering::Release);
                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );

        // CachedReader approach
        group.bench_with_input(
            BenchmarkId::new("cached_reader", num_threads),
            &num_threads,
            |b, &num_threads| {
                b.iter_custom(|iters| {
                    let gen_swap = Arc::new(GenSwap::new(42u64));
                    let barrier = Arc::new(AtomicBool::new(false));

                    let handles: Vec<_> = (0..num_threads)
                        .map(|_| {
                            let gen_swap = Arc::clone(&gen_swap);
                            let barrier = Arc::clone(&barrier);
                            thread::spawn(move || {
                                let mut reader = gen_swap.reader();

                                // Wait for all threads to be ready
                                while !barrier.load(Ordering::Acquire) {
                                    thread::yield_now();
                                }

                                for _ in 0..iters {
                                    black_box(reader.get());
                                }
                            })
                        })
                        .collect();

                    barrier.store(true, Ordering::Release);
                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );
    }

    group.finish();
}

/// Benchmark mixed read/write workload
/// One writer, N readers
fn mixed_read_write(c: &mut Criterion) {
    let mut group = c.benchmark_group("mixed_read_write");
    group.measurement_time(Duration::from_secs(10));

    for num_readers in [1, 2, 4, 8] {
        let reads_per_thread = 50_000;

        // ArcSwap approach
        group.bench_with_input(
            BenchmarkId::new("arcswap_load_full", num_readers),
            &num_readers,
            |b, &num_readers| {
                b.iter_custom(|_iters| {
                    let arc_swap = Arc::new(ArcSwap::from(Arc::new(0u64)));
                    let stop_flag = Arc::new(AtomicBool::new(false));

                    // Spawn readers
                    let reader_handles: Vec<_> = (0..num_readers)
                        .map(|_| {
                            let arc_swap = Arc::clone(&arc_swap);
                            thread::spawn(move || {
                                let mut count = 0;
                                while count < reads_per_thread {
                                    black_box(arc_swap.load_full());
                                    count += 1;
                                }
                            })
                        })
                        .collect();

                    // Spawn writer
                    let writer_arc_swap = Arc::clone(&arc_swap);
                    let writer_stop = Arc::clone(&stop_flag);
                    let writer = thread::spawn(move || {
                        let mut value = 0u64;
                        while !writer_stop.load(Ordering::Acquire) {
                            value += 1;
                            writer_arc_swap.store(Arc::new(value));
                            thread::sleep(Duration::from_micros(100));
                        }
                    });

                    let start = Instant::now();

                    for handle in reader_handles {
                        handle.join().unwrap();
                    }

                    stop_flag.store(true, Ordering::Release);
                    writer.join().unwrap();

                    start.elapsed()
                })
            },
        );

        // CachedReader approach
        group.bench_with_input(
            BenchmarkId::new("cached_reader", num_readers),
            &num_readers,
            |b, &num_readers| {
                b.iter_custom(|_iters| {
                    let gen_swap = Arc::new(GenSwap::new(0u64));
                    let stop_flag = Arc::new(AtomicBool::new(false));

                    // Spawn readers
                    let reader_handles: Vec<_> = (0..num_readers)
                        .map(|_| {
                            let gen_swap = Arc::clone(&gen_swap);
                            thread::spawn(move || {
                                let mut reader = gen_swap.reader();
                                let mut count = 0;
                                while count < reads_per_thread {
                                    black_box(reader.get());
                                    count += 1;
                                }
                            })
                        })
                        .collect();

                    // Spawn writer
                    let writer_gen_swap = Arc::clone(&gen_swap);
                    let writer_stop = Arc::clone(&stop_flag);
                    let writer = thread::spawn(move || {
                        let mut value = 0u64;
                        while !writer_stop.load(Ordering::Acquire) {
                            value += 1;
                            writer_gen_swap.update(value);
                            thread::sleep(Duration::from_micros(100));
                        }
                    });

                    let start = Instant::now();

                    for handle in reader_handles {
                        handle.join().unwrap();
                    }

                    stop_flag.store(true, Ordering::Release);
                    writer.join().unwrap();

                    start.elapsed()
                })
            },
        );
    }

    group.finish();
}

/// Benchmark contention on updates
fn update_contention(c: &mut Criterion) {
    let mut group = c.benchmark_group("update_contention");

    for num_writers in [1, 2, 4] {
        let updates_per_thread = 1000;

        // ArcSwap updates
        group.bench_with_input(
            BenchmarkId::new("arcswap_update", num_writers),
            &num_writers,
            |b, &num_writers| {
                b.iter_custom(|_iters| {
                    let arc_swap = Arc::new(ArcSwap::from(Arc::new(0u64)));

                    let handles: Vec<_> = (0..num_writers)
                        .map(|thread_id| {
                            let arc_swap = Arc::clone(&arc_swap);
                            thread::spawn(move || {
                                for i in 0..updates_per_thread {
                                    let value = (thread_id * updates_per_thread + i) as u64;
                                    arc_swap.store(Arc::new(value));
                                }
                            })
                        })
                        .collect();

                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );

        // GenSwap updates
        group.bench_with_input(
            BenchmarkId::new("generational_swap_update", num_writers),
            &num_writers,
            |b, &num_writers| {
                b.iter_custom(|_iters| {
                    let gen_swap = Arc::new(GenSwap::new(0u64));

                    let handles: Vec<_> = (0..num_writers)
                        .map(|thread_id| {
                            let gen_swap = Arc::clone(&gen_swap);
                            thread::spawn(move || {
                                for i in 0..updates_per_thread {
                                    let value = (thread_id * updates_per_thread + i) as u64;
                                    gen_swap.update(value);
                                }
                            })
                        })
                        .collect();

                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );
    }

    group.finish();
}

/// Benchmark RCU with contention
fn rcu_contention(c: &mut Criterion) {
    let mut group = c.benchmark_group("rcu_contention");

    for num_threads in [1, 2, 4, 8] {
        let increments_per_thread = 250;

        // ArcSwap RCU
        group.bench_with_input(
            BenchmarkId::new("arcswap_rcu", num_threads),
            &num_threads,
            |b, &num_threads| {
                b.iter_custom(|_iters| {
                    let arc_swap = Arc::new(ArcSwap::from(Arc::new(0u64)));

                    let handles: Vec<_> = (0..num_threads)
                        .map(|_| {
                            let arc_swap = Arc::clone(&arc_swap);
                            thread::spawn(move || {
                                for _ in 0..increments_per_thread {
                                    arc_swap.rcu(|current| Arc::new(**current + 1));
                                }
                            })
                        })
                        .collect();

                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );

        // GenSwap RCU
        group.bench_with_input(
            BenchmarkId::new("generational_swap_rcu", num_threads),
            &num_threads,
            |b, &num_threads| {
                b.iter_custom(|_iters| {
                    let gen_swap = Arc::new(GenSwap::new(0u64));

                    let handles: Vec<_> = (0..num_threads)
                        .map(|_| {
                            let gen_swap = Arc::clone(&gen_swap);
                            thread::spawn(move || {
                                for _ in 0..increments_per_thread {
                                    gen_swap.rcu(|&n| n + 1);
                                }
                            })
                        })
                        .collect();

                    let start = Instant::now();

                    for handle in handles {
                        handle.join().unwrap();
                    }

                    start.elapsed()
                })
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    concurrent_read_throughput,
    mixed_read_write,
    update_contention,
    rcu_contention
);
criterion_main!(benches);
