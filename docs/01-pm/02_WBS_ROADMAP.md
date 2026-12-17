# 02 — WBS & Roadmap

## 1. Work Breakdown Structure (WBS)
```
1.0 LiteRAW Studio 1.0
├── 1.1 Quản lý dự án (PM)
│   ├── 1.1.1 Charter, kế hoạch, ngân sách
│   ├── 1.1.2 Sprint ceremonies, báo cáo tuần
│   ├── 1.1.3 Quản lý rủi ro & blocker
│   └── 1.1.4 Quản lý stakeholder, beta program
├── 1.2 Discovery & Research
│   ├── 1.2.1 Research tool LR/ACR/PS & plugin CN (done v0)
│   ├── 1.2.2 Research trend VN/CN/JP/KR + xác minh bằng ảnh mẫu
│   ├── 1.2.3 Khung "đẹp theo ngữ cảnh" + context profiles
│   ├── 1.2.4 Phỏng vấn 10–15 photographer VN (định tính)
│   └── 1.2.5 Khảo sát định lượng (Google Form, ≥150 phản hồi)
├── 1.3 Business Analysis & Requirements
│   ├── 1.3.1 BRD, persona, journey
│   ├── 1.3.2 User story + acceptance criteria
│   ├── 1.3.3 SRS chức năng, NFR, i18n
│   └── 1.3.4 RTM, Definition of Done
├── 1.4 UX/UI
│   ├── 1.4.1 IA, wireframe, prototype (Figma)
│   ├── 1.4.2 Design system & component
│   ├── 1.4.3 Tooltip catalog vi/en
│   ├── 1.4.4 Onboarding
│   └── 1.4.5 Sổ hướng dẫn (user guide) vi/en
├── 1.5 Kiến trúc & nền tảng
│   ├── 1.5.1 ADR, kiến trúc C4
│   ├── 1.5.2 Monorepo, CI skeleton, dev env WSL
│   └── 1.5.3 Spike: LibRaw FFI build MSVC, wgpu trong Tauri, ONNX DirectML
├── 1.6 Core Imaging (Rust)
│   ├── 1.6.1 RAW decode + metadata + embedded preview
│   ├── 1.6.2 Demosaic GPU (Bayer, X-Trans)
│   ├── 1.6.3 Color pipeline, profile, LUT
│   ├── 1.6.4 Tone/curve/HSL/grading/detail/lens/crop
│   ├── 1.6.5 Preview pyramid, node cache, tile export
│   └── 1.6.6 Export encoders + ICC
├── 1.7 Masking & AI
│   ├── 1.7.1 Brush/gradient/range mask
│   ├── 1.7.2 AI runtime (ort + DirectML), model registry, tải model
│   ├── 1.7.3 Subject/sky/person/face-parsing mask
│   └── 1.7.4 Heal/clone/remove (LaMa)
├── 1.8 Retouch
│   ├── 1.8.1 Làm mịn da (high-pass, trung tính xám D&B, FS, AI)
│   ├── 1.8.2 Blemish auto, nếp nhăn, quầng thâm, đều màu da
│   ├── 1.8.3 Mắt/răng/môi
│   ├── 1.8.4 Face-aware liquify
│   └── 1.8.5 Beauty guardrails
├── 1.9 Look & Preset
│   ├── 1.9.1 Preset engine + Amount + import .xmp/.cube
│   ├── 1.9.2 Effects: grain, vignette, glow, halation, tia sáng, light leak
│   ├── 1.9.3 Context profiles
│   └── 1.9.4 Trend pack (≥ 30 preset đã xác minh)
├── 1.10 App shell & UX implementation
│   ├── 1.10.1 Thư viện/duyệt/cull
│   ├── 1.10.2 Panel develop/retouch/effects/export
│   ├── 1.10.3 History/undo/snapshot, before/after
│   ├── 1.10.4 i18n runtime vi↔en
│   ├── 1.10.5 Tooltip system + guide viewer
│   ├── 1.10.6 Batch/sync/nhóm theo người
│   └── 1.10.7 Settings, GPU select, license UI, update UI
├── 1.11 QA
│   ├── 1.11.1 Test strategy, test data
│   ├── 1.11.2 Unit/integration/golden/E2E automation
│   ├── 1.11.3 Performance & GPU compatibility
│   └── 1.11.4 Beta UAT
├── 1.12 DevOps & Packaging
│   ├── 1.12.1 CI/CD GitHub Actions
│   ├── 1.12.2 NSIS installer, ký code, portable
│   ├── 1.12.3 Auto-update + kênh beta
│   ├── 1.12.4 Terraform hạ tầng (R2/CDN/Worker/Sentry)
│   └── 1.12.5 Observability, crash report
├── 1.13 Legal & Business
│   ├── 1.13.1 License bên thứ ba, clean-room
│   ├── 1.13.2 Privacy policy (Luật 91/2025/QH15 + NĐ 356/2025), EULA
│   └── 1.13.3 Thanh toán, license key, website landing
└── 1.14 Release & Support
    ├── 1.14.1 Release process, go/no-go
    ├── 1.14.2 Kênh hỗ trợ, FAQ, video hướng dẫn
    └── 1.14.3 Hậu kiểm 30 ngày sau GA
```

## 2. Roadmap (Gantt)
```mermaid
gantt
  title LiteRAW Studio 1.0 (tuần 1 = 2027-01-04)
  dateFormat YYYY-MM-DD
  axisFormat %d/%m
  section Discovery
  Research + phỏng vấn + khảo sát     :p0a, 2027-01-04, 21d
  UX wireframe + design system        :p0b, 2027-01-11, 21d
  Spike kỹ thuật (LibRaw/wgpu/ORT)    :p0c, 2027-01-04, 14d
  section Build
  P1 Core RAW pipeline                :p1, 2027-01-25, 28d
  P2 Masking & AI & heal              :p2, after p1, 21d
  P3 Retouch chân dung                :p3, after p2, 28d
  P4 Look/preset/effects/trend pack   :p4, after p3, 14d
  P5 Batch, perf, i18n, guide         :p5, 2027-04-19, 21d
  section Ship
  Beta đóng + hardening               :p6, 2027-05-10, 21d
  Packaging + RC + GA                 :p7, 2027-05-31, 14d
  section Liên tục
  CI/CD + QA automation               :q, 2027-01-18, 150d
  Trend Curator cập nhật preset       :t, 2027-01-04, 165d
```

## 3. Release plan
| Bản | Thời điểm | Nội dung | Đối tượng |
|---|---|---|---|
| 0.1 internal "First light" | T7 | Mở/chỉnh RAW cơ bản, export | Team |
| 0.3 alpha | T14 | + mask, heal, retouch da, liquify | Team + 5 photographer thân |
| 0.8 beta | T19 | Feature complete, vi/en, guide, installer ký, auto-update | 30–50 beta |
| 1.0 RC | T23 | Bug fix, perf | Beta |
| 1.0 GA | T24 | Phát hành | Công khai |
| 1.1 | GA+6 tuần | Body reshape, makeup AI (thử), tiếng Trung | |
| 2.0 | GA+6 tháng | Tether, HDR/Pano, marketplace preset, macOS | |
