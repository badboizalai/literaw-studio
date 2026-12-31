//! SPEC-P08 T-P08-09, REQ-P08-13: thư viện LUT `<dir>/{index.json, <id>.lutbin, <id>.src}`.
//!
//! Lớp này chỉ biết byte và id; bản ghi (`LutRecord`, ở `literaw-io`) đi qua dạng JSON để
//! `literaw-core` không phụ thuộc ngược `literaw-io`. Ghi nguyên tử: temp + rename,
//! `index.json` ghi sau `.lutbin`.

#![allow(clippy::missing_errors_doc, clippy::must_use_candidate)]

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use literaw_color::lut::LutLimits;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum LutLibraryError {
    #[error("lut library io: {0}")]
    Io(#[from] io::Error),
    #[error("lut library index invalid: {0}")]
    Index(#[from] serde_json::Error),
}

/// id = `u_` + 16 hex đầu của blake3 (REQ-P08-13; plan §2.9 băm chính `.lutbin`).
pub fn lut_id(lutbin: &[u8]) -> String {
    format!("u_{}", &blake3::hash(lutbin).to_hex()[..16])
}

pub struct LutLibrary {
    dir: PathBuf,
}

impl LutLibrary {
    /// View the library during rendering without creating it or cleaning import temp files.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Tạo thư mục nếu thiếu và dọn tệp tạm còn sót (kill giữa lúc ghi).
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, LutLibraryError> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        for e in fs::read_dir(&dir)? {
            let p = e?.path();
            if p.extension().is_some_and(|x| x == "tmp") {
                fs::remove_file(p)?;
            }
        }
        Ok(Self { dir })
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join("index.json")
    }

    pub fn lutbin_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.lutbin"))
    }

    fn src_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.src"))
    }

    /// Mỗi phần tử có trường `"id"`.
    pub fn list(&self) -> Result<Vec<Value>, LutLibraryError> {
        match fs::read(self.index_path()) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn read_lutbin(&self, id: &str) -> io::Result<Vec<u8>> {
        fs::read(self.lutbin_path(id))
    }

    /// Resolve a registered LUT by ID. The sidecar supplies an identifier, never a path.
    pub fn read_render_lutbin(&self, id: &str) -> Option<Vec<u8>> {
        if !(id.starts_with("u_") || id.starts_with("b_"))
            || !id.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'@' | b'.')
            })
            || !self.list().ok()?.iter().any(|record| record["id"] == id)
        {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(self.lutbin_path(id))
            .ok()?
            .take(LutLimits::MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 <= LutLimits::MAX_FILE_BYTES).then_some(bytes)
    }

    /// Nhập `.lutbin` chuẩn hóa + bản gốc; cùng nội dung ⇒ cùng id, không nhân bản.
    /// `record(id)` dựng bản ghi chỉ khi id mới. Trả `(id, mới?)`.
    pub fn import(
        &self,
        lutbin: &[u8],
        src: &[u8],
        record: impl FnOnce(&str) -> Value,
    ) -> Result<(String, bool), LutLibraryError> {
        let id = lut_id(lutbin);
        let mut index = self.list()?;
        if index.iter().any(|r| r["id"] == id.as_str()) {
            return Ok((id, false));
        }
        write_atomic(&self.src_path(&id), src)?;
        write_atomic(&self.lutbin_path(&id), lutbin)?;
        index.push(record(&id));
        self.write_index(&index)?;
        Ok((id, true))
    }

    /// Gỡ khỏi index trước, rồi xóa tệp. `false` nếu id không có.
    pub fn remove(&self, id: &str) -> Result<bool, LutLibraryError> {
        let mut index = self.list()?;
        let n = index.len();
        index.retain(|r| r["id"] != id);
        if index.len() == n {
            return Ok(false);
        }
        self.write_index(&index)?;
        for p in [self.lutbin_path(id), self.src_path(id)] {
            match fs::remove_file(p) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(true)
    }

    fn write_index(&self, index: &[Value]) -> Result<(), LutLibraryError> {
        write_atomic(&self.index_path(), &serde_json::to_vec_pretty(index)?)?;
        Ok(())
    }
}

fn write_atomic(to: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, to)
}
