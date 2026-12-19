//! Pool rayon dùng chung của pipeline CPU; đổi `performance.threads` thì dựng lại, không khởi động lại app (REQ-P11-13).

use std::thread;

/// Giới hạn theo settings `performance.threads` (1–64).
const MAX_THREADS: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ThreadsError {
    #[error("không dựng được pool rayon: {0}")]
    Build(#[from] rayon::ThreadPoolBuildError),
}

/// `0` = tự động. Mặc định = số luồng logic − 1 (tối thiểu 1).
// shortcut: dùng số luồng logic thay cho số lõi vật lý, cần API sysinfo để lấy lõi thật.
#[must_use]
pub fn resolve_threads(requested: usize) -> usize {
    if requested == 0 {
        let logical = thread::available_parallelism().map_or(2, usize::from);
        logical.saturating_sub(1).max(1)
    } else {
        requested.clamp(1, MAX_THREADS)
    }
}

pub struct CpuPool {
    threads: usize,
    pool: rayon::ThreadPool,
}

impl CpuPool {
    /// # Errors
    /// Trả `ThreadsError::Build` nếu rayon không dựng được pool.
    pub fn new(requested: usize) -> Result<Self, ThreadsError> {
        let threads = resolve_threads(requested);
        Ok(Self {
            threads,
            pool: build(threads)?,
        })
    }

    /// Chỉ dựng lại khi số luồng thực đổi.
    /// # Errors
    /// Trả `ThreadsError::Build` nếu rayon không dựng được pool mới (pool cũ giữ nguyên).
    pub fn set_threads(&mut self, requested: usize) -> Result<(), ThreadsError> {
        let threads = resolve_threads(requested);
        if threads != self.threads {
            self.pool = build(threads)?;
            self.threads = threads;
        }
        Ok(())
    }

    #[must_use]
    pub fn threads(&self) -> usize {
        self.threads
    }

    #[must_use]
    pub fn pool(&self) -> &rayon::ThreadPool {
        &self.pool
    }
}

fn build(threads: usize) -> Result<rayon::ThreadPool, ThreadsError> {
    Ok(rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("literaw-cpu-{i}"))
        .build()?)
}

// TC-UNIT-PYR-004 — đổi threads xây lại pool ngay, không cần khởi động lại
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_threads_rebuilds_pool_in_place() {
        let mut p = CpuPool::new(4).expect("pool");
        assert_eq!(p.pool().current_num_threads(), 4);
        p.set_threads(2).expect("rebuild");
        assert_eq!(p.threads(), 2);
        assert_eq!(p.pool().current_num_threads(), 2);
        p.set_threads(2).expect("no-op");
        assert_eq!(p.pool().current_num_threads(), 2);
    }

    #[test]
    fn zero_means_auto_and_is_bounded() {
        let auto = resolve_threads(0);
        assert!((1..=MAX_THREADS).contains(&auto));
        assert_eq!(resolve_threads(1000), MAX_THREADS);
    }
}
