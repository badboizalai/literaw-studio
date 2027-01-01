#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use literaw_app::ipc::storage::{MovableDir, StorageState};
use literaw_app::paths::AppPaths;
use literaw_app::webview_check::{StartupError, preflight};
use literaw_core::settings::Settings;

fn resolve(exe: &Path, installed: &Path) -> AppPaths {
    AppPaths::resolve(
        exe,
        Some(&installed.join("Roaming")),
        Some(&installed.join("Local")),
    )
    .unwrap()
}

fn portable(exe: &Path) {
    fs::write(exe.with_file_name("portable.flag"), []).unwrap();
}

// TC-UNIT-PKG-003
#[test]
fn installed_roots_keep_literaw_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let paths = resolve(&dir.path().join("literaw-studio.exe"), dir.path());
    assert!(!paths.is_portable());
    assert_eq!(paths.config(), dir.path().join("Roaming/LiteRAW"));
    assert_eq!(paths.data_local(), dir.path().join("Local/LiteRAW"));
    assert_eq!(
        paths.webview_data(),
        dir.path().join("Local/LiteRAW/webview")
    );
    let custom = dir.path().join("moved logs");
    assert_eq!(paths.storage_override(&custom), Some(custom.as_path()));
}

// TC-UNIT-PKG-003
#[test]
fn unpacked_portable_uses_exe_directory_and_contains_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let unpacked = dir.path().join("Giải nén LiteRAW");
    fs::create_dir(&unpacked).unwrap();
    let exe = unpacked.join("literaw-studio.exe");
    portable(&exe);
    let installed = dir.path().join("appdata");
    let paths = resolve(&exe, &installed);
    assert!(paths.is_portable());
    assert_eq!(paths.config(), unpacked.join("data/config"));
    assert_eq!(paths.data_local(), unpacked.join("data"));
    assert_eq!(paths.webview_data(), unpacked.join("data/webview"));
    preflight(&paths, || true).unwrap();
    assert!(!installed.exists());

    let custom = paths.data_local().join("custom/cache");
    assert_eq!(paths.storage_override(&custom), Some(custom.as_path()));
    assert_eq!(paths.storage_override(paths.data_local()), None);
    assert_eq!(paths.storage_override(&installed), None);
    assert_eq!(paths.storage_override(Path::new("relative")), None);
    assert_eq!(
        paths.storage_override(&paths.data_local().join("../outside")),
        None
    );

    let storage = StorageState::for_paths(&paths);
    let mut settings = Settings::default();
    settings.paths.cache_dir = Some(custom.to_str().unwrap().to_owned());
    settings.paths.models_dir = Some(installed.join("models").to_str().unwrap().to_owned());
    assert_eq!(storage.resolve_dir(MovableDir::Cache, &settings), custom);
    assert_eq!(
        storage.resolve_dir(MovableDir::Models, &settings),
        unpacked.join("data/models")
    );
}

// TC-UNIT-PKG-003
#[test]
fn missing_webview_exits_before_creating_any_app_data() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("literaw-studio.exe");
    for portable_mode in [false, true] {
        if portable_mode {
            portable(&exe);
        }
        let paths = resolve(&exe, dir.path());
        let err = preflight(&paths, || false).unwrap_err();
        assert!(matches!(err, StartupError::MissingWebview));
        assert_eq!(err.exit_code(), 3);
        assert!(!paths.data_local().exists());
    }
}

// TC-UNIT-PKG-003
#[test]
fn unavailable_portable_data_never_falls_back_to_installed() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("literaw-studio.exe");
    portable(&exe);
    let paths = resolve(&exe, dir.path());
    // A file at the data root forces a deterministic write failure, even as an administrator.
    fs::write(paths.data_local(), b"sentinel").unwrap();
    assert_eq!(preflight(&paths, || true).unwrap_err().exit_code(), 4);
    assert_eq!(fs::read(paths.data_local()).unwrap(), b"sentinel");
    assert!(!dir.path().join("Local").exists());
    assert!(!dir.path().join("Roaming").exists());
}

// TC-UNIT-PKG-003
#[test]
#[cfg(unix)]
fn read_only_portable_data_is_rejected() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("literaw-studio.exe");
    portable(&exe);
    let paths = resolve(&exe, dir.path());
    let data = paths.data_local();
    fs::create_dir(data).unwrap();
    let original = fs::metadata(data).unwrap().permissions();
    fs::set_permissions(data, fs::Permissions::from_mode(0o555)).unwrap();
    let denied = fs::write(data.join("permission-check"), []).is_err();
    let result = preflight(&paths, || true);
    fs::set_permissions(data, original).unwrap();
    // Privileged test processes can write even to a directory with no write bits.
    if denied {
        assert_eq!(result.unwrap_err().exit_code(), 4);
        assert!(!dir.path().join("Local").exists());
    }
}

// TC-UNIT-PKG-003
#[test]
#[cfg(unix)]
fn portable_rejects_redirects_outside_its_data_directory() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("literaw-studio.exe");
    portable(&exe);
    let paths = resolve(&exe, dir.path());
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(paths.data_local()).unwrap();
    let redirected = paths.data_local().join("webview");
    std::os::unix::fs::symlink(&outside, &redirected).unwrap();
    assert_eq!(paths.storage_override(&redirected.join("new")), None);
    assert_eq!(preflight(&paths, || true).unwrap_err().exit_code(), 4);
    assert_eq!(outside.read_dir().unwrap().count(), 0);
}

// TC-UNIT-PKG-003
#[test]
#[cfg(unix)]
fn unpacked_binary_fails_before_tauri_when_data_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let unpacked = dir.path().join("Giải nén LiteRAW");
    fs::create_dir(&unpacked).unwrap();
    let exe = unpacked.join("literaw-app");
    fs::copy(env!("CARGO_BIN_EXE_literaw-app"), &exe).unwrap();
    portable(&exe);
    fs::write(unpacked.join("data"), b"sentinel").unwrap();
    let appdata = dir.path().join("appdata");
    let output = std::process::Command::new(exe)
        .current_dir(dir.path())
        .env("GDK_BACKEND", "x11")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("APPDATA", &appdata)
        .env("LOCALAPPDATA", &appdata)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let message = String::from_utf8(output.stderr).unwrap();
    let vi = message.find("Không thể ghi dữ liệu").unwrap();
    let en = message.find("Could not save data").unwrap();
    assert!(vi < en);
    assert!(!appdata.exists());
}
