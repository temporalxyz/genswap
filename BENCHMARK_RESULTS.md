# Benchmark Results

Performance analysis of `genswap` compared to `ArcSwap`.

**Test Environment:** macOS (Darwin 25.0.0), Rust 1.85+, Criterion 0.5

---

## Executive Summary

| Scenario | Performance vs ArcSwap |
|----------|------------------------|
| Single-threaded cache hit | **5.7x faster** |
| Multi-threaded (8 threads) | **1635x faster** |
| 99% cache hit rate | **3.2x faster** |
| 99.9% cache hit rate | **5.4x faster** |

**Why so fast?**
- No refcount operations on cache hit (only atomic generation check)
- No cache line contention (each thread has own cached Arc)
- Perfect scaling with thread count

---

## Baseline Read Performance

Single-threaded microbenchmarks:

| Operation | Latency | vs ArcSwap load_full |
|-----------|---------|---------------------|
| atomic_load (baseline) | 0.567 ns | 7.3x faster |
| **cached_reader_hit** | **0.721 ns** | **5.7x faster** |
| arcswap_load | 2.99 ns | 1.4x faster |
| arc_clone | 3.77 ns | 1.1x faster |
| arcswap_load_full | 4.13 ns | baseline |
| cached_reader_miss | 5.57 ns | 1.3x slower |

**Key Insight:** CachedReader adds only 154ps overhead vs raw atomic load, while being 5.7x faster than load_full().

---

## Multi-Threaded Performance

Concurrent read throughput (all threads reading continuously):

| Threads | ArcSwap | CachedReader | Speedup |
|---------|---------|--------------|---------|
| 1 | 4.67 ns | 0.39 ns | **12x** |
| 2 | 39.0 ns | 0.41 ns | **95x** |
| 4 | 140.0 ns | 0.40 ns | **350x** |
| 8 | 654.0 ns | 0.40 ns | **1635x** |

**Why the massive difference?**
- **ArcSwap:** Every `load_full()` does atomic refcount increment/decrement → cache line ping-pong between cores
- **CachedReader:** Only reads generation counter (shared read-only) → no contention

ArcSwap degrades by 140x from 1→8 threads. CachedReader stays constant at ~0.4ns.

---

## Update Frequency Impact

Performance with varying cache hit rates:

| Update Frequency | Hit Rate | CachedReader | ArcSwap | Result |
|-----------------|---------|--------------|---------|--------|
| Every 1 op | 0% | 54.0 ns | 4.13 ns | ArcSwap 13x faster |
| Every 10 ops | 90% | 5.65 ns | 4.13 ns | ArcSwap 1.4x faster |
| Every 100 ops | 99% | 1.29 ns | 4.11 ns | **GenSwap 3.2x faster** |
| Every 1000 ops | 99.9% | 0.764 ns | 4.11 ns | **GenSwap 5.4x faster** |
| Every 10000 ops | 99.99% | 0.728 ns | 4.13 ns | **GenSwap 5.7x faster** |

**Sweet spot:** >99% cache hit rate (typical for configuration data)

---

## Technical Explanation

### The Cache Coherence Problem

**ArcSwap approach:**
```rust
// Every call does this:
Arc::clone() → fetch_add(refcount) → ... → fetch_sub(refcount)
```
Problem: `fetch_add` requires exclusive cache line ownership. With multiple threads:
1. Thread A increments refcount → cache line becomes "Modified" on CPU A
2. Thread B wants to increment → must invalidate CPU A's cache → wait ~100-200ns
3. Repeat for every thread → serialized access

**GenSwap approach:**
```rust
// Hot path:
reader.get() → load(generation) → compare → return cached_arc
```
Solution: Only reads generation counter. Cache line stays "Shared" across all CPUs → all threads read in parallel.

### Memory Overhead

- `GenSwap<T>`: 16 bytes
- `CachedReader<T>`: 24 bytes + 1 Arc<T> per reader
- Example: 100 readers = 2.4 KB overhead

---

## When to Use

### Use GenSwap when:

✅ Read-heavy workloads (>95% reads)
✅ Multi-threaded with frequent reads
✅ Configuration data (feature flags, rate limits, etc.)
✅ Updates are rare, reads are hot path

### Use ArcSwap directly when:

❌ Write-heavy (<90% reads)
❌ High update frequency
❌ Single-threaded with few reads
❌ Need immediate consistency

---

## Running Benchmarks

```bash
# All benchmarks
cargo bench

# Specific groups
cargo bench baseline_reads
cargo bench concurrent_read_throughput

# View results
open target/criterion/report/index.html
```

---

## Conclusion

GenSwap delivers **5-1600x faster reads** in read-heavy scenarios by eliminating atomic refcount operations and cache line contention.

The Arc-based API (`Arc<GenSwap<T>>`) adds minimal overhead (~1.4ns on miss) while eliminating lifetime constraints, making it easy to use in real applications.

**Best for:** Configuration management, shared state in multi-threaded servers, any scenario where `ArcSwap::load_full()` is a bottleneck with high cache hit rates (>99%).
