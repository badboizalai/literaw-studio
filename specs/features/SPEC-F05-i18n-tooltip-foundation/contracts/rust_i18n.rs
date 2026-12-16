//! PHÁC THẢO — SPEC-F05 REQ-F05-22. Vị trí: crates/literaw-app/src/i18n.rs
//! Chỉ dùng cho chuỗi NATIVE (menu hệ thống, tray, tiêu đề dialog native). Lỗi core KHÔNG dịch ở Rust
//! (trả ErrorCode/messageKey — SPEC-F04).

use std::collections::HashMap;

pub struct Catalog { locale: String, maps: HashMap<String, HashMap<String, String>> /* locale -> flat key -> value */ }

impl Catalog {
    /// Nạp các locale nhúng: include_str!("../../../locales/vi.json"), en.json; flatten lồng nhau -> "a.b.c".
    pub fn embedded() -> Self { unimplemented!() }
    pub fn set_locale(&mut self, id: &str) { /* nếu không có -> giữ cũ + warn */ }
    /// Tra: locale hiện hành -> "en" -> key (không panic). Thay {name} đơn giản (không plural ở native).
    pub fn tr(&self, key: &str, params: &[(&str, &str)]) -> String { unimplemented!() }
}
// Tích hợp: lắng nghe settings://changed{keys:["locale"]} -> catalog.set_locale -> rebuild menu native.
