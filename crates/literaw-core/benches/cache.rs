//! TC-PERF-PIPE-002 (lookup part): `NodeCache` lookup and insert stay within 10 µs.

use std::hint::black_box;
use std::sync::Arc;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::graph::{
    CacheBudget, CacheEntry, CacheKey, CachePayload, MemoryNodeCache, NodeCache, NodeId,
};

const ENTRIES: u32 = 1024;

fn key(i: u32) -> CacheKey {
    let mut k = [0; 32];
    k[..4].copy_from_slice(&i.to_le_bytes());
    CacheKey(k)
}

fn entry() -> CacheEntry {
    let payload = CachePayload::Gpu(Arc::new(()));
    CacheEntry::new(payload, 1, NodeId("N07"), 0, "bench".into())
}

fn cache(c: &mut Criterion) {
    // Full cache, so every insert of a new key also evicts.
    let cache = MemoryNodeCache::new(CacheBudget {
        gpu_bytes: u64::from(ENTRIES),
        cpu_bytes: 0,
    });
    for i in 0..ENTRIES {
        assert!(cache.insert(key(i), entry()).is_ok());
    }
    c.bench_function("cache_lookup", |b| {
        b.iter(|| cache.get(black_box(&key(ENTRIES / 2))));
    });
    let mut next = ENTRIES;
    c.bench_function("cache_insert_evict", |b| {
        b.iter(|| {
            next = next.wrapping_add(1);
            cache.insert(key(next), entry())
        });
    });
}

criterion_group!(benches, cache);
criterion_main!(benches);
