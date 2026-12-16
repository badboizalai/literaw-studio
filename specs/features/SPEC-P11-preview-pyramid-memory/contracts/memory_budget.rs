// PHÁC THẢO hợp đồng — SPEC-P11 ngân sách bộ nhớ. Vị trí: crates/literaw-pipeline/src/memory/.
// Nguồn số: 02_IMAGE_PIPELINE §7; SPEC-P02 REQ-P02-13 (NodeCache budget). Bảng tham số: memory-budget.json.

#[derive(Clone, Copy, Debug)]
pub struct MachineInfo {
    pub ram_total: u64,
    pub ram_available: u64,
    pub vram_dedicated: u64,        // 0 nếu UMA
    pub uma: bool,
    pub tier: super::GpuTier,
    pub ai_resident_vram: u64,      // M02 báo (DEC-035)
}

#[derive(Clone, Copy, Debug)]
pub struct MemoryBudget {
    pub vram_preview: u64,          // rời: min(0.45·VRAM, 1.5 GB); UMA: min(0.25·RAM khả dụng, 1 GB); trừ ai_resident_vram
    pub vram_export_peak: u64,      // 0.45 GB
    pub ram_working: u64,           // 24MP: 800 MB … 102MP: 1.8 GB (theo megapixel ảnh đang mở)
    pub node_cache_cpu: u64,        // 512 MB (P02)
    pub l0_tile_cache_tiles: u16,   // 64 (512²) — giảm theo bậc suy giảm
    pub max_sessions: u8,           // 1..=3
}
pub fn compute_budget(m: &MachineInfo, megapixels: f32, settings_max_sessions: u8) -> MemoryBudget { unimplemented!() }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category { Mosaic, Pyramid, L0Tiles, NodeCache, Masks, Export, EmbeddedPrefetch, Staging }

/// Hạch toán (REQ-P11-10); mọi cấp phát GPU/CPU lớn (> 1 MB) đi qua `reserve`.
pub trait MemoryLedger: Send + Sync {
    fn reserve(&self, session: u64, cat: Category, bytes: u64, gpu: bool) -> Result<Reservation, OverBudget>;
    fn snapshot(&self) -> LedgerSnapshot;      // cho `dev_memory_stats` / thanh trạng thái U01 (không đường dẫn)
}
pub struct Reservation; // Drop → trả lại
pub struct OverBudget { pub cat: Category, pub need: u64, pub free: u64 }
pub struct LedgerSnapshot { pub ram_used: u64, pub vram_used: u64, pub by_cat: Vec<(Category, u64, bool)>, pub degrade: DegradeStep }

/// Thang suy giảm (REQ-P11-11), áp tuần tự, phục hồi khi dùng < 70 % ngân sách trong 10 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DegradeStep {
    None = 0,
    EvictOffscreen = 1,      // tile L0/L1 không thấy
    ShrinkInactive = 2,      // session không hoạt động chỉ giữ L3 + params   → dev://degraded{reason:'low_memory'}
    LowerLevel = 3,          // settled +1 level, tile 100 % 256², export tile 512²
    CpuExecutor = 4,         // generation hiện tại chạy CPU                   → dev://degraded{reason:'cpu_fallback'}
}

/// REQ-P11-12
pub trait SessionResidency {
    fn on_open(&mut self, new_session: u64) -> Vec<u64>;   // trả session cần giải phóng (đã autosave qua P13)
    fn touch(&mut self, session: u64);
    fn release_gpu(&mut self, session: u64);               // giữ params + L4
}
