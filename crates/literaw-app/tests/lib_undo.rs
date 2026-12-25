use literaw_app::library::undo::{MAX_STEPS, UndoStack};
use proptest::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct Edit {
    idx: usize,
    before: u8,
    after: u8,
}

// TC-UNIT-LIB-006
proptest! {
    #[test]
    fn undo_all_restores_initial_state(
        init in prop::array::uniform4(0u8..=5),
        ops in prop::collection::vec((0usize..4, 0u8..=5), 0..=MAX_STEPS),
    ) {
        let mut state = init;
        let mut stack = UndoStack::new();
        for (idx, value) in ops {
            stack.push(Edit { idx, before: state[idx], after: value });
            state[idx] = value;
        }
        while let Some(e) = stack.undo() {
            state[e.idx] = e.before;
        }
        prop_assert_eq!(state, init);
    }
}

// TC-UNIT-LIB-006
#[test]
fn push_after_undo_clears_redo() {
    let mut s = UndoStack::new();
    s.push(1);
    s.push(2);
    assert_eq!(s.undo(), Some(&2));
    s.push(3);
    assert_eq!(s.redo(), None);
    assert_eq!(s.undo(), Some(&3));
    assert_eq!(s.undo(), Some(&1));
    assert_eq!(s.undo(), None);
}

// TC-UNIT-LIB-006
#[test]
fn keeps_at_most_max_steps_dropping_oldest() {
    let mut s = UndoStack::new();
    for i in 0..=MAX_STEPS {
        s.push(i);
    }
    let undone: Vec<usize> = std::iter::from_fn(|| s.undo().copied()).collect();
    assert_eq!(undone.len(), MAX_STEPS);
    assert_eq!(undone.first(), Some(&MAX_STEPS));
    assert_eq!(undone.last(), Some(&1));
}

// TC-UNIT-LIB-006
#[test]
fn redo_replays_in_original_order() {
    let mut s = UndoStack::new();
    s.push('a');
    s.push('b');
    assert_eq!(s.undo(), Some(&'b'));
    assert_eq!(s.undo(), Some(&'a'));
    assert_eq!(s.redo(), Some(&'a'));
    assert_eq!(s.redo(), Some(&'b'));
    assert_eq!(s.redo(), None);
}

// TC-UNIT-LIB-006: the same stack behind the `lib_undo`/`lib_redo` IPC commands.
#[allow(clippy::expect_used)]
mod commands {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};

    use literaw_app::commands::lib;
    use literaw_app::ipc::error::{ErrorCode, IpcError};
    use literaw_app::library::undo::LibraryOp;
    use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
    use tauri::webview::InvokeRequest;
    use tauri::{WebviewWindow, WebviewWindowBuilder};

    struct Silent;
    impl LibrarySink for Silent {
        fn scan_progress(&self, _: LibScanProgress) {}
        fn changed(&self, _: LibChanged) {}
    }

    /// Adds `delta` to a shared value; fails without touching it while `broken` is set.
    struct Add {
        value: Arc<AtomicI32>,
        broken: Arc<AtomicBool>,
        delta: i32,
    }

    impl Add {
        fn apply(&self, delta: i32) -> Result<(), IpcError> {
            if self.broken.load(SeqCst) {
                return Err(IpcError::new(ErrorCode::Permission));
            }
            self.value.fetch_add(delta, SeqCst);
            Ok(())
        }
    }

    impl LibraryOp for Add {
        fn name(&self) -> &'static str {
            "rating"
        }
        fn undo(&mut self, _: &Library) -> Result<(), IpcError> {
            self.apply(-self.delta)
        }
        fn redo(&mut self, _: &Library) -> Result<(), IpcError> {
            self.apply(self.delta)
        }
    }

    struct Fixture {
        library: Library,
        webview: WebviewWindow<MockRuntime>,
        value: Arc<AtomicI32>,
        broken: Arc<AtomicBool>,
        _app: tauri::App<MockRuntime>,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("tmp");
            let library =
                Library::open(dir.path().join("index.db"), Arc::new(Silent)).expect("library");
            let app = mock_builder()
                .manage(library.clone())
                .invoke_handler(tauri::generate_handler![lib::lib_undo, lib::lib_redo])
                .build(mock_context(tauri::test::noop_assets()))
                .expect("app");
            let webview = WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
                .build()
                .expect("webview");
            Self {
                library,
                webview,
                value: Arc::default(),
                broken: Arc::default(),
                _app: app,
                _dir: dir,
            }
        }

        fn act(&self, delta: i32) {
            self.value.fetch_add(delta, SeqCst);
            self.library.record(Add {
                value: self.value.clone(),
                broken: self.broken.clone(),
                delta,
            });
        }

        fn invoke(&self, cmd: &str) -> Result<Value, Value> {
            let url = if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            };
            let request = InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().expect("url"),
                body: InvokeBody::Json(json!({})),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_string(),
            };
            get_ipc_response(&self.webview, request).map(|b| b.deserialize().expect("json"))
        }

        fn step(&self, cmd: &str) -> (Value, i32) {
            let out = self.invoke(cmd).expect("command");
            (out["op"].clone(), self.value.load(SeqCst))
        }
    }

    #[test]
    fn undo_and_redo_apply_in_order_and_empty_is_null() {
        let f = Fixture::new();
        assert_eq!(f.step("lib_undo"), (Value::Null, 0));
        assert_eq!(f.step("lib_redo"), (Value::Null, 0));
        f.act(1);
        f.act(10);
        assert_eq!(f.step("lib_undo"), (json!("rating"), 1));
        assert_eq!(f.step("lib_undo"), (json!("rating"), 0));
        assert_eq!(f.step("lib_undo"), (Value::Null, 0));
        assert_eq!(f.step("lib_redo"), (json!("rating"), 1));
        assert_eq!(f.step("lib_redo"), (json!("rating"), 11));
        assert_eq!(f.step("lib_redo"), (Value::Null, 11));
    }

    #[test]
    fn a_new_operation_clears_redo() {
        let f = Fixture::new();
        f.act(1);
        f.step("lib_undo");
        f.act(10);
        assert_eq!(f.step("lib_redo"), (Value::Null, 10));
        assert_eq!(f.step("lib_undo"), (json!("rating"), 0));
        assert_eq!(f.step("lib_undo"), (Value::Null, 0));
    }

    #[test]
    fn a_failed_step_stays_where_it_was() {
        let f = Fixture::new();
        f.act(1);
        f.act(10);
        f.broken.store(true, SeqCst);
        let err = f.invoke("lib_undo").expect_err("undo fails");
        assert_eq!(err["code"], json!(ErrorCode::Permission));
        assert_eq!(f.step("lib_redo"), (Value::Null, 11));
        f.broken.store(false, SeqCst);
        assert_eq!(f.step("lib_undo"), (json!("rating"), 1));

        f.broken.store(true, SeqCst);
        f.invoke("lib_redo").expect_err("redo fails");
        f.broken.store(false, SeqCst);
        assert_eq!(f.step("lib_redo"), (json!("rating"), 11));
        assert_eq!(f.step("lib_undo"), (json!("rating"), 1));
        assert_eq!(f.step("lib_undo"), (json!("rating"), 0));
    }
}
