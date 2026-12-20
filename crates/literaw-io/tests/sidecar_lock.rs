//! Soft lock `.lock` + heartbeat + take-over tests (REQ-P13-15, AC-P13-12).
#![allow(clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use literaw_io::sidecar::{
    FileSoftLock, LOCK_HEARTBEAT_INTERVAL, LOCK_TTL, LockClock, LockError, LockInfo, SoftLock,
    lock_path,
};

struct FakeClock(AtomicU64);

impl FakeClock {
    fn new(unix_secs: u64) -> Arc<Self> {
        Arc::new(Self(AtomicU64::new(unix_secs)))
    }

    fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

impl LockClock for FakeClock {
    fn now_unix_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn temp_sidecar(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("literaw_lock_{tag}_{}_{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir.join("IMG_0001.CR3.literaw.json")
}

// TC-UNIT-SIDE-011
#[test]
fn tc_unit_side_011_alive_lock_rejects_and_stale_lock_is_replaced() {
    assert_eq!(LOCK_TTL.as_secs(), 120);
    assert_eq!(LOCK_HEARTBEAT_INTERVAL.as_secs(), 30);

    let sidecar = temp_sidecar("alive_and_stale");
    let lock_file = lock_path(&sidecar);
    let clock = FakeClock::new(1_700_000_000);

    let inst_a = FileSoftLock::with_identity(
        "inst-a".to_owned(),
        "a1b2c3d4".to_owned(),
        1001,
        clock.clone(),
    );
    let inst_b = FileSoftLock::with_identity(
        "inst-b".to_owned(),
        "e5f60718".to_owned(),
        2002,
        clock.clone(),
    );

    // Instance A acquires lock at t=0.
    let guard_a = inst_a.acquire(&sidecar).expect("A acquires fresh lock");
    assert!(lock_file.exists());

    // Advance 10 s: lock is still alive -> B gets Locked(A).
    clock.advance(10);
    let err = inst_b
        .acquire(&sidecar)
        .expect_err("B must see alive lock from A");
    match err {
        LockError::Locked(holder) => {
            assert_eq!(holder.instance_id, "inst-a");
            assert_eq!(holder.host_hash, "a1b2c3d4");
            assert_eq!(holder.pid, 1001);
        }
        LockError::Io(kind) => panic!("expected LockError::Locked, got Io({kind:?})"),
    }

    // Boundary: at t=120 s (age == 120 s) lock is still alive.
    clock.advance(110);
    assert!(matches!(
        inst_b.acquire(&sidecar),
        Err(LockError::Locked(_))
    ));

    // Advance to t=130 s (age == 130 s > 120 s): lock is expired -> B acquires and replaces it.
    clock.advance(10);
    let guard_b = inst_b
        .acquire(&sidecar)
        .expect("B must acquire expired lock at 130 s");
    assert_eq!(guard_b.info().instance_id, "inst-b");

    let on_disk: LockInfo =
        serde_json::from_slice(&fs::read(&lock_file).expect("read lock")).expect("parse lock");
    assert_eq!(on_disk.instance_id, "inst-b");

    // Dropping stale guard_a must NOT delete guard_b's lock file.
    drop(guard_a);
    assert!(lock_file.exists());

    // Dropping guard_b removes the lock file.
    drop(guard_b);
    assert!(!lock_file.exists());
}

// TC-UNIT-SIDE-011
#[test]
fn tc_unit_side_011_heartbeat_extends_lease_and_take_over_replaces_holder() {
    let sidecar = temp_sidecar("heartbeat_takeover");
    let lock_file = lock_path(&sidecar);
    let clock = FakeClock::new(1_700_000_000);

    let inst_a = FileSoftLock::with_identity(
        "inst-a".to_owned(),
        "11112222".to_owned(),
        3003,
        clock.clone(),
    );
    let inst_b = FileSoftLock::with_identity(
        "inst-b".to_owned(),
        "33334444".to_owned(),
        4004,
        clock.clone(),
    );

    let mut guard_a = inst_a.acquire(&sidecar).expect("A acquires");
    let initial_hb = guard_a.info().heartbeat_utc.clone();

    // Advance 90 s and refresh heartbeat -> lock stays alive at t=150 s (age=60 s).
    clock.advance(90);
    guard_a.heartbeat().expect("A refreshes heartbeat");
    assert_ne!(guard_a.info().heartbeat_utc, initial_hb);

    clock.advance(60);
    assert!(matches!(
        inst_b.acquire(&sidecar),
        Err(LockError::Locked(_))
    ));

    // B explicitly takes over the alive lock.
    let guard_b = inst_b.take_over(&sidecar).expect("B takes over");
    assert_eq!(guard_b.info().instance_id, "inst-b");

    let on_disk: LockInfo =
        serde_json::from_slice(&fs::read(&lock_file).expect("read lock")).expect("parse lock");
    assert_eq!(on_disk.instance_id, "inst-b");

    // Dropping A does not remove B's lock; dropping B does.
    drop(guard_a);
    assert!(lock_file.exists());
    drop(guard_b);
    assert!(!lock_file.exists());
}
