//! TC-UNIT-SHELL-011 (core half): `app_get_memory` sums the host and its child processes.
use literaw_app::shell::app_memory::{app_memory, descendants};

// TC-UNIT-SHELL-011: the whole tree below the root, no strangers, safe with pid-reuse cycles.
#[test]
fn descendants_walks_the_tree_only() {
    // (pid, parent)
    let procs = [(1, 0), (10, 1), (11, 10), (12, 11), (20, 1), (10_000, 99)];
    let mut got = descendants(10, &procs);
    got.sort_unstable();
    assert_eq!(got, [11, 12]);
    assert_eq!(descendants(5, &[(5, 6), (6, 5)]), [6]);
}

// TC-UNIT-SHELL-011: a real reading of this process, and a child shows up as extra memory.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn reads_this_process_and_its_children() {
    assert!(app_memory().expect("memory").working_set_mb > 0);

    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("ping", &["-n", "10", "127.0.0.1"])
    } else {
        ("sleep", &["10"])
    };
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawn");
    let with_child = app_memory().expect("memory");
    child.kill().expect("kill");
    child.wait().expect("wait");
    assert!(with_child.webview_mb.is_some());
}
