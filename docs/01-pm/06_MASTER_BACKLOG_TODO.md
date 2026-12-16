# 06 — Master backlog: TẤT CẢ việc cần làm

> Danh sách việc cấp dự án (không phải user story). Mỗi việc có ID `T-xx.yy`, owner, sprint dự kiến. Chi tiết kỹ thuật: `07-engineering/04_IMPLEMENTATION_PLAN.md`; user story: `02-ba/03_USER_STORIES.md`.

## T-01 Quản lý & tổ chức
- [ ] T-01.01 Chốt team, vai trò, RACI; tuyển Color Scientist + AI Eng (PM, S0)
- [ ] T-01.02 Lập GitHub org/repo, Projects board, label, milestone M0–M8 (PM, S0)
- [ ] T-01.03 Kick-off, duyệt Charter/BRD/SRS (PO, S0)
- [ ] T-01.04 Báo cáo tuần, burn-down, risk review mỗi sprint (PM, liên tục)
- [ ] T-01.05 Mua máy test GPU, license phần mềm tham chiếu hợp lệ (LR/PS) cho black-box test (PM, S0)
- [ ] T-01.06 Tư vấn luật: reverse engineering, BVDLCN, EULA, thương hiệu (PM, S1)
- [ ] T-01.07 Chọn tên thương mại, đăng ký domain, kiểm tra nhãn hiệu (PO, S3)

## T-02 Research & tiêu chuẩn đẹp
- [x] T-02.01 Research tool LR/ACR/PS, plugin CN, tech stack (v0)
- [x] T-02.02 Research trend VN/CN, beauty standards theo ngữ cảnh (v0 — độ tin cậy thấp-TB)
- [ ] T-02.03 Đọc trang gốc lấy thông số thật, cập nhật presets_vn/cn.json (TC, S0)
- [ ] T-02.04 Thu thập thủ công từ TikTok/Douyin/小红书/FB/IG: 20 tài khoản/ trend, ảnh mẫu (link), mô tả (TC, S0–S1)
- [ ] T-02.05 Phỏng vấn 10–15 photographer VN (cưới, kỷ yếu, studio, Fuji street) (BA, S0–S1)
- [ ] T-02.06 Khảo sát định lượng ≥150 phản hồi: tool dùng nhiều, máy, mức retouch, giá chấp nhận (BA, S1)
- [ ] T-02.07 Buổi đánh giá mù (blind A/B) preset & mức retouch với 30 người xem VN (IMG, S1)
- [ ] T-02.08 Chốt context_profiles.json v1 + guardrail thresholds (IMG/AI, S1)
- [ ] T-02.09 Black-box đo Lightroom (REA-02) & "一键磨皮" (REA-03) theo playbook (IMG, S1–S2)
- [ ] T-02.10 Trend watch hằng tháng → cập nhật preset pack (TC, liên tục)

## T-03 BA & Requirements
- [ ] T-03.01 Duyệt BRD, persona, journey (PO, S0)
- [ ] T-03.02 Hoàn thiện user story + AC, ước lượng (BA+team, S0–S1)
- [ ] T-03.03 SRS/NFR/i18n duyệt, RTM (BA, S1)
- [ ] T-03.04 Glossary VN/EN/CN duyệt bởi photographer (BA, S1)

## T-04 UX/UI & nội dung
- [ ] T-04.01 Wireframe → prototype Figma 5 module (FE/UX, S0–S1)
- [ ] T-04.02 Usability test prototype với 5 người (UX, S1)
- [ ] T-04.03 Design system & component library Svelte (FE, S2–S3)
- [ ] T-04.04 Tooltip catalog vi/en ≥ 90 mục, review bởi photographer (BA/UX, S3–S8)
- [ ] T-04.05 GIF/ảnh before-after cho rich tooltip (UX, S7–S10)
- [ ] T-04.06 Sổ hướng dẫn vi đầy đủ + en (BA/UX, S6–S10)
- [ ] T-04.07 Onboarding + sample photos có quyền sử dụng (UX, S8)
- [ ] T-04.08 Video hướng dẫn ngắn (YouTube/TikTok) cho launch (Marketing, S10–S11)

## T-05 Nền tảng kỹ thuật
- [ ] T-05.01 Monorepo Cargo + pnpm, crate skeleton (TL, S0)
- [ ] T-05.02 Dev env WSL (script cài đặt) (TL, S0)
- [ ] T-05.03 Spike LibRaw FFI + MSVC build trên Actions (TL, S0)
- [ ] T-05.04 Spike hiển thị wgpu trong Tauri (TL/FE, S0)
- [ ] T-05.05 Spike ORT + DirectML (AI, S0)
- [ ] T-05.06 ADR 001–010 duyệt (TL, S0–S1)

## T-06 Core imaging → T-10 App (chi tiết ở Implementation Plan)
- [ ] T-06 RAW decode, demosaic, màu, tone, HSL, grading, detail, lens, crop, export (S1–S3)
- [ ] T-07 Mask, AI runtime, model registry/CDN, subject/sky/face parsing, heal/remove (S4–S5)
- [ ] T-08 Retouch: 4 mode mịn da, blemish, D&B, mắt/răng/môi, liquify, guardrails (S5–S6)
- [ ] T-09 Preset engine, .xmp/.cube import, effects, context profiles, trend pack ≥30 (S7)
- [ ] T-10 Library/cull, panels, history, before/after, i18n runtime, tooltip, guide viewer, batch, settings, license UI, update UI (S2–S9)

## T-11 QA
- [ ] T-11.01 Test strategy duyệt; test data (BLK-002) (QA, S0–S1)
- [ ] T-11.02 Unit + integration trong CI từ S1; coverage gate (QA, liên tục)
- [ ] T-11.03 Golden image job nightly (QA, S2)
- [ ] T-11.04 E2E Playwright/tauri-driver (QA, S6–S9)
- [ ] T-11.05 Perf bench vs Lightroom trên 4 máy (QA, S8–S10)
- [ ] T-11.06 i18n & accessibility audit (QA, S9–S10)
- [ ] T-11.07 Beta UAT, SUS/NPS (QA/BA, S9–S10)

## T-12 DevOps, đóng gói, hạ tầng
- [ ] T-12.01 CI PR/nightly/release workflows (QA/TL, S0–S2)
- [ ] T-12.02 cargo-deny + model license gate (TL, S1)
- [ ] T-12.03 NSIS installer vi/en, file association, WebView2 (QA, S8)
- [ ] T-12.04 Ký code (BLK-004) (QA, S8)
- [ ] T-12.05 Tauri updater + kênh beta/stable, khóa minisign (QA, S9)
- [ ] T-12.06 Terraform: R2 + CDN + Worker (update manifest, license, model download) + Sentry (TL, S8–S9)
- [ ] T-12.07 Crash report + log + telemetry opt-in (TL, S9)
- [ ] T-12.08 Bản portable zip (QA, S10)

## T-13 Legal & Business
- [ ] T-13.01 Bảng license bên thứ ba + NOTICE trong app (TL, S9)
- [ ] T-13.02 Privacy policy, EULA (PM+luật sư, S8)
- [ ] T-13.03 License key ed25519, trial, activation (TL, S8–S9)
- [ ] T-13.04 Kênh thanh toán VN (VNPay/MoMo/chuyển khoản) + quốc tế (Paddle/Lemon Squeezy) (PM, S9)
- [ ] T-13.05 Landing page vi/en, giá, FAQ (PO, S10)

## T-14 Release & Support
- [ ] T-14.01 Release process, go/no-go checklist (PM, S9)
- [ ] T-14.02 Kênh hỗ trợ: Zalo OA, Facebook group, email; SLA (PM, S10)
- [ ] T-14.03 GA 1.0 (PO, S11)
- [ ] T-14.04 Hậu kiểm 30 ngày, kế hoạch 1.1 (PM, GA+4w)
