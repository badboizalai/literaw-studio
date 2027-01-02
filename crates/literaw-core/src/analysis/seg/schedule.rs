//! SPEC-M05 T-M05-12 — lập lịch ưu tiên cho A05 trên CPU khi session đang tương tác (REQ-M05-15, AC-M05-10).
//!
//! - Giới hạn số luồng worker của A05 ở `max(1, physical_cores - 2)` để giữ tối thiểu hai lõi vật
//!   lý cho UI và render tương tác.
//! - Nhường tại mọi biên stage (`checkpoint`) khi có session đang kéo slider hoặc trong cửa sổ
//!   `SETTLE`, và phản hồi hủy ngay trong thời gian chờ.

use std::cell::RefCell;
use std::sync::{Arc, OnceLock};
use std::thread;

use literaw_ai::parsing::ParseError;
use literaw_ai::runtime::AiError;
use tokio_util::sync::CancellationToken;

/// Cổng nhường giữa các stage A05 khi phiên chỉnh sửa đang tương tác.
pub trait StageYield: Send + Sync {
    /// Trả `true` khi phiên đang render tương tác hoặc đang trong cửa sổ `SETTLE`.
    fn is_interacting(&self) -> bool;

    /// Chờ cho đến khi phiên hết tương tác; trả `Err(ParseError::Cancelled)` nếu bị hủy.
    ///
    /// # Errors
    /// Trả [`ParseError::Cancelled`] khi `cancel` được kích hoạt trong lúc chờ.
    fn wait_idle(&self, cancel: &CancellationToken) -> Result<(), ParseError>;
}

thread_local! {
    static ACTIVE_YIELD: RefCell<Option<Arc<dyn StageYield>>> = const { RefCell::new(None) };
}

struct ActiveYieldGuard {
    previous: Option<Arc<dyn StageYield>>,
}

impl ActiveYieldGuard {
    fn push(gate: Option<Arc<dyn StageYield>>) -> Self {
        let previous = ACTIVE_YIELD.with(|slot| slot.replace(gate));
        Self { previous }
    }
}

impl Drop for ActiveYieldGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE_YIELD.with(|slot| {
            let _ = slot.replace(previous);
        });
    }
}

/// Số lõi vật lý của máy hiện tại.
///
/// - Windows: truy vấn `GetLogicalProcessorInformation` qua `literaw_ai::provider::dxgi`.
/// - Linux: đọc topology `physical_package_id` + `core_id` trong `/sys/devices/system/cpu`.
/// - Fallback: `std::thread::available_parallelism()`, tối thiểu 1.
#[must_use]
pub fn physical_cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(detect_physical_cores)
}

fn detect_physical_cores() -> usize {
    if let Some(cores) = literaw_ai::provider::dxgi::physical_cores()
        && cores > 0
    {
        return cores;
    }
    #[cfg(target_os = "linux")]
    if let Some(cores) = linux_physical_cores()
        && cores > 0
    {
        return cores;
    }
    thread::available_parallelism().map_or(1, usize::from)
}

#[cfg(target_os = "linux")]
fn linux_physical_cores() -> Option<usize> {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    let entries = fs::read_dir(Path::new("/sys/devices/system/cpu")).ok()?;
    let mut cores = BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(rest) = name.strip_prefix("cpu") else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let topo = entry.path().join("topology");
        let pkg = fs::read_to_string(topo.join("physical_package_id")).ok();
        let core = fs::read_to_string(topo.join("core_id")).ok();
        if let (Some(pkg), Some(core)) = (pkg, core) {
            cores.insert((pkg.trim().to_owned(), core.trim().to_owned()));
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

/// Trần số luồng CPU cho A05 khi có phiên tương tác: `max(1, physical_cores - 2)`.
#[must_use]
pub const fn interactive_thread_cap(physical_cores: usize) -> usize {
    let capped = physical_cores.saturating_sub(2);
    if capped == 0 { 1 } else { capped }
}

fn shared_a05_pool() -> Option<Arc<rayon::ThreadPool>> {
    static POOL: OnceLock<Option<Arc<rayon::ThreadPool>>> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = interactive_thread_cap(physical_cores());
        build_pool(threads).ok().map(Arc::new)
    })
    .clone()
}

fn build_pool(threads: usize) -> Result<rayon::ThreadPool, ParseError> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .thread_name(|i| format!("literaw-a05-{i}"))
        .build()
        .map_err(|e| AiError::Runtime(format!("failed to build A05 rayon pool: {e}")).into())
}

/// Lập lịch chạy nền cho A05 trên CPU: giới hạn luồng và nhường tại biên stage.
#[derive(Clone)]
pub struct SegSchedule {
    max_threads: usize,
    pool: Option<Arc<rayon::ThreadPool>>,
    yield_gate: Option<Arc<dyn StageYield>>,
}

impl SegSchedule {
    /// Dùng pool dùng chung giới hạn ở `max(1, physical_cores - 2)` luồng cùng cổng nhường `gate`.
    #[must_use]
    pub fn for_gate(gate: Arc<dyn StageYield>) -> Self {
        let max_threads = interactive_thread_cap(physical_cores());
        Self {
            max_threads,
            pool: shared_a05_pool(),
            yield_gate: Some(gate),
        }
    }

    /// Dựng lịch với số luồng chỉ định rõ (dùng cho kiểm thử hoặc cấu hình tùy biến).
    ///
    /// # Errors
    /// Trả lỗi runtime nếu Rayon không dựng được thread pool.
    pub fn with_threads(
        max_threads: usize,
        yield_gate: Option<Arc<dyn StageYield>>,
    ) -> Result<Self, ParseError> {
        let max_threads = max_threads.max(1);
        let pool = Arc::new(build_pool(max_threads)?);
        Ok(Self {
            max_threads,
            pool: Some(pool),
            yield_gate,
        })
    }

    /// Chạy trực tiếp trên pool hiện tại, không nhường (mặc định cho gọi đồng bộ/unit test).
    #[must_use]
    pub fn unbounded() -> Self {
        Self {
            max_threads: rayon::current_num_threads(),
            pool: None,
            yield_gate: None,
        }
    }

    /// Số luồng tối đa mà lịch này cấp cho A05.
    #[must_use]
    pub const fn max_threads(&self) -> usize {
        self.max_threads
    }

    /// Kiểm tra hủy và nhường nếu phiên đang tương tác.
    ///
    /// # Errors
    /// Trả [`ParseError::Cancelled`] nếu tác vụ bị hủy.
    pub fn checkpoint(&self, cancel: &CancellationToken) -> Result<(), ParseError> {
        checkpoint_with(self.yield_gate.as_deref(), cancel)
    }

    /// Thực thi toàn bộ tác vụ A05 trong pool giới hạn luồng với cổng nhường gắn ở biên stage.
    ///
    /// # Errors
    /// Trả lỗi hủy hoặc lỗi từ `work`.
    pub fn run<T: Send>(
        &self,
        cancel: &CancellationToken,
        work: impl FnOnce() -> Result<T, ParseError> + Send,
    ) -> Result<T, ParseError> {
        self.checkpoint(cancel)?;
        let gate = self.yield_gate.clone();
        let invoke = move || {
            let _guard = ActiveYieldGuard::push(gate);
            work()
        };
        if let Some(pool) = &self.pool {
            pool.install(invoke)
        } else {
            invoke()
        }
    }
}

/// Điểm kiểm tra ở mỗi biên stage A05: kiểm tra hủy và nhường nếu luồng hiện tại đang có `StageYield`.
pub(crate) fn checkpoint(cancel: &CancellationToken) -> Result<(), ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    let gate = ACTIVE_YIELD.with(|slot| slot.borrow().clone());
    checkpoint_with(gate.as_deref(), cancel)
}

fn checkpoint_with(
    gate: Option<&dyn StageYield>,
    cancel: &CancellationToken,
) -> Result<(), ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    if let Some(gate) = gate
        && gate.is_interacting()
    {
        gate.wait_idle(cancel)?;
    }
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    struct FlagGate {
        busy: AtomicBool,
        waits: AtomicUsize,
    }

    impl FlagGate {
        fn new(busy: bool) -> Self {
            Self {
                busy: AtomicBool::new(busy),
                waits: AtomicUsize::new(0),
            }
        }
    }

    impl StageYield for FlagGate {
        fn is_interacting(&self) -> bool {
            self.busy.load(Ordering::SeqCst)
        }

        fn wait_idle(&self, cancel: &CancellationToken) -> Result<(), ParseError> {
            self.waits.fetch_add(1, Ordering::SeqCst);
            while self.busy.load(Ordering::SeqCst) {
                if cancel.is_cancelled() {
                    return Err(ParseError::Cancelled);
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
    }

    // TC-PERF-SEG-002: công thức trần luồng và pool Rayon giới hạn đúng số luồng.
    #[test]
    fn thread_cap_and_bounded_pool_size() {
        assert_eq!(interactive_thread_cap(0), 1);
        assert_eq!(interactive_thread_cap(1), 1);
        assert_eq!(interactive_thread_cap(2), 1);
        assert_eq!(interactive_thread_cap(3), 1);
        assert_eq!(interactive_thread_cap(4), 2);
        assert_eq!(interactive_thread_cap(8), 6);
        assert_eq!(interactive_thread_cap(16), 14);
        assert!(physical_cores() >= 1);

        let cancel = CancellationToken::new();
        let gate = Arc::new(FlagGate::new(false));
        let sched = SegSchedule::for_gate(gate);
        let observed = sched
            .run(&cancel, || Ok(rayon::current_num_threads()))
            .expect("pool run");
        assert_eq!(observed, interactive_thread_cap(physical_cores()));

        let custom = SegSchedule::with_threads(2, None).expect("custom pool");
        let observed_custom = custom
            .run(&cancel, || Ok(rayon::current_num_threads()))
            .expect("custom run");
        assert_eq!(observed_custom, 2);
    }

    // TC-PERF-SEG-002: nhường tại biên stage giữa hai bước khi phiên đang tương tác.
    #[test]
    fn yields_between_stages_and_restores_scope() {
        let gate = Arc::new(FlagGate::new(false));
        let cancel = CancellationToken::new();
        let stage = Arc::new(AtomicUsize::new(0));

        let worker = {
            let gate = Arc::clone(&gate);
            let cancel = cancel.clone();
            let stage = Arc::clone(&stage);
            thread::spawn(move || {
                let sched =
                    SegSchedule::with_threads(1, Some(Arc::clone(&gate) as _)).expect("sched");
                sched.run(&cancel, || {
                    stage.store(1, Ordering::SeqCst);
                    gate.busy.store(true, Ordering::SeqCst);
                    checkpoint(&cancel)?;
                    stage.store(2, Ordering::SeqCst);
                    Ok(())
                })
            })
        };

        while stage.load(Ordering::SeqCst) < 1 {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(30));
        assert_eq!(stage.load(Ordering::SeqCst), 1);
        assert!(gate.waits.load(Ordering::SeqCst) >= 1);

        gate.busy.store(false, Ordering::SeqCst);
        worker.join().expect("join").expect("ok");
        assert_eq!(stage.load(Ordering::SeqCst), 2);
        // Thread-local phải được khôi phục sau khi thoát `run`.
        assert!(ACTIVE_YIELD.with(|slot| slot.borrow().is_none()));
    }
}
