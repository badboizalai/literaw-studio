//! SPEC-P08 T-P08-12: logic IPC `look_*` trên thư viện LUT (REQ-P08-13). Hald chờ T-P08-11.
use super::error::{ErrorCode, IpcError};
use literaw_color::lut::{LutError, LutLimits};
use literaw_core::error::CoreError;
use literaw_core::graph::LutLoader;
use literaw_core::library::luts::{LutLibrary, LutLibraryError, lut_id};
use literaw_core::nodes::look::encode::InputSpace;
use literaw_io::lut::{LutInputSpace, LutKind, LutRecord, LutSourceFormat, cube, lutbin};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime};

/// Preview and export read the same local library used by the import commands.
pub(crate) fn render_loader<R: Runtime>(app: &AppHandle<R>) -> Option<LutLoader> {
    let lib = app
        .try_state::<Arc<LutLibrary>>()
        .map(|state| Arc::clone(state.inner()))
        .or_else(|| {
            super::commands::lut_dir()
                .ok()
                .map(|dir| Arc::new(LutLibrary::at(dir)))
        })?;
    Some(Arc::new(move |id| {
        let (cube, space) = lutbin::decode(&lib.read_render_lutbin(id)?).ok()?;
        let space = match space {
            LutInputSpace::DisplaySrgb => InputSpace::DisplaySrgb,
            LutInputSpace::DisplayRec709G24 => InputSpace::DisplayRec709G24,
            LutInputSpace::SceneLogLiteraw => InputSpace::SceneLogLiteraw,
        };
        Some((Arc::new(cube), space))
    }))
}

/// Mở thư viện tại `dir` (`%APPDATA%/LiteRAW/luts` ở lớp lệnh).
///
/// # Errors
/// I/O errors khi tạo thư mục hoặc đọc index.
pub fn open(dir: PathBuf) -> Result<LutLibrary, IpcError> {
    LutLibrary::open(dir).map_err(lib_err)
}

/// Đọc `.cube` từ đĩa, từ chối tệp > 64 MiB trước khi nạp vào bộ nhớ (REQ-P08-02).
///
/// # Errors
/// `E_INVALID_ARG{path:"lut", reason:"too_large"}`; `E_NOT_FOUND`; I/O errors.
pub fn read_cube_file(path: &Path) -> Result<Vec<u8>, IpcError> {
    let len = std::fs::metadata(path).map_err(io_err)?.len();
    if len > LutLimits::MAX_FILE_BYTES {
        return Err(invalid_lut("too_large", None));
    }
    std::fs::read(path).map_err(io_err)
}

/// Phân tích `.cube`, chuẩn hóa và lưu `.lutbin` (dùng lại nếu trùng id).
///
/// # Errors
/// `E_INVALID_ARG{path:"lut"|"hald", reason, line?}`; I/O errors khi ghi thư viện.
pub fn import_cube(
    lib: &LutLibrary,
    src: &[u8],
    name: &str,
    space: LutInputSpace,
) -> Result<LutRecord, IpcError> {
    let cube = lutbin::normalize(cube::parse(src).map_err(|e| lut_err(&e))?);
    let bin = lutbin::encode(&cube, space).ok_or_else(|| invalid_lut("empty", None))?;
    let rec = LutRecord {
        id: lut_id(&bin),
        name: name.to_owned(),
        kind: match (&cube.shaper, &cube.lut3d) {
            (Some(_), Some(_)) => LutKind::Shaper3d,
            (Some(_), None) => LutKind::Lut1d,
            _ => LutKind::Lut3d,
        },
        size3d: cube.lut3d.as_ref().map(|l| l.size),
        size1d: cube.shaper.as_ref().map(|l| l.size),
        input_space: space,
        source_format: LutSourceFormat::Cube,
        builtin: false,
        // shortcut: imported_at để trống, thêm RFC 3339 khi UI cần hiển thị ngày nhập.
        imported_at: None,
        license_note: None,
    };
    let value = serde_json::to_value(&rec).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    lib.import(&bin, src, |_| value).map_err(lib_err)?;
    Ok(rec)
}

/// Danh sách bản ghi trong index.
///
/// # Errors
/// `E_UNKNOWN` nếu index hỏng; I/O errors.
pub fn list(lib: &LutLibrary) -> Result<Vec<LutRecord>, IpcError> {
    lib.list()
        .map_err(lib_err)?
        .into_iter()
        .map(|v| serde_json::from_value(v).map_err(|_| IpcError::new(ErrorCode::Unknown)))
        .collect()
}

/// Gỡ LUT khỏi thư viện; `E_NOT_FOUND` nếu id không có.
///
/// # Errors
/// `E_NOT_FOUND` khi id không có; I/O errors.
pub fn remove(lib: &LutLibrary, id: &str) -> Result<(), IpcError> {
    if lib.remove(id).map_err(lib_err)? {
        Ok(())
    } else {
        Err(IpcError::new(ErrorCode::NotFound))
    }
}

/// Xuất LUT đã lưu ra `.cube`. Chỉ nhận id có trong index (không đọc đường dẫn tùy ý).
///
/// # Errors
/// `E_NOT_FOUND` khi id không có; I/O errors.
pub fn export_cube(lib: &LutLibrary, id: &str, dest: &Path) -> Result<(), IpcError> {
    // The webview chooses `dest`: never let it overwrite anything but a `.cube` (originals are read-only).
    if !dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cube"))
    {
        return Err(invalid_lut("extension", None));
    }
    if !lib.list().map_err(lib_err)?.iter().any(|r| r["id"] == id) {
        return Err(IpcError::new(ErrorCode::NotFound));
    }
    let bin = lib.read_lutbin(id).map_err(io_err)?;
    let (cube, _) = lutbin::decode(&bin).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    std::fs::write(dest, cube::write(&cube)).map_err(io_err)
}

fn invalid_lut(reason: &str, line: Option<u32>) -> IpcError {
    let e = IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", "lut")
        .with_param("reason", reason);
    match line {
        Some(l) => e.with_param("line", f64::from(l)),
        None => e,
    }
}

fn lut_err(e: &LutError) -> IpcError {
    match e {
        LutError::Invalid { reason, line } => invalid_lut(&format!("{reason:?}"), *line),
        LutError::Hald(reason) => IpcError::new(ErrorCode::InvalidArg)
            .with_param("path", "hald")
            .with_param("reason", *reason),
    }
}

fn io_err(e: std::io::Error) -> IpcError {
    IpcError::from(CoreError::Io(e))
}

fn lib_err(e: LutLibraryError) -> IpcError {
    match e {
        LutLibraryError::Io(io) => io_err(io),
        LutLibraryError::Index(_) => IpcError::new(ErrorCode::Unknown),
    }
}
