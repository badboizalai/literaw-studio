# 03 — Sprint plan (12 sprint × 2 tuần)

Ceremony: Planning (thứ Hai tuần 1, 2h), Daily 15', Review + demo ảnh thật (thứ Sáu tuần 2), Retro 45'. Tool: GitHub Projects (hoặc Jira/Linear). Definition of Ready: story có AC, thiết kế, dữ liệu test. Definition of Done: xem `03-requirements/05_ACCEPTANCE_CRITERIA_MVP.md`.

| Sprint | Tuần | Mục tiêu sprint (Sprint Goal) | Hạng mục chính | Demo |
|---|---|---|---|---|
| S0 | 1–2 | Nền móng | Repo, CI skeleton, dev env WSL; spike LibRaw FFI + MSVC build; spike wgpu-in-Tauri; spike ORT DirectML; phỏng vấn photographer | Hello-window hiển thị RAW decode thô |
| S1 | 3–4 | Research freeze + decode | Trend pack v0, context profiles, wireframe duyệt; LibRaw decode 7 hãng, embedded preview, EXIF | Duyệt thư mục RAW nhanh |
| S2 | 5–6 | Develop cơ bản | Demosaic GPU, WB, exposure, tone, curve, export JPEG; golden test đầu tiên | Chỉnh & xuất ảnh |
| S3 | 7–8 | Màu đầy đủ (M2) | HSL, color grading, profile/LUT .cube, detail/NR, lens (lensfun), crop; i18n framework + tooltip component | Before/after, đổi vi↔en |
| S4 | 9–10 | Mask (M3) | Brush/gradient/range mask; ORT runtime, model registry, subject/sky/face parsing; heal/clone | Mask AI 1 click |
| S5 | 11–12 | Retouch I | Remove (LaMa), mịn da high-pass + FS, blemish auto | Da mịn giữ texture |
| S6 | 13–14 | Retouch II (M4) | Trung tính xám D&B auto, đều màu da, mắt/răng/môi, liquify mặt, guardrails | Ảnh chân dung hoàn chỉnh |
| S7 | 15–16 | Look | Preset engine + Amount, import .xmp, effects (grain, glow, halation, tia sáng), context profile UI | Áp "Tone kem – Kỷ yếu" |
| S8 | 17–18 | Batch & polish | Batch/sync, nhóm theo người, history/snapshot, user guide viewer, onboarding | Batch 200 ảnh |
| S9 | 19–20 | Beta (M5/M6) | Perf tuning, NSIS + ký code, auto-update beta, crash report; phát hành beta | Beta build |
| S10 | 21–22 | Hardening | Fix bug beta, GPU compat, accessibility, nội dung guide/tooltip hoàn chỉnh | Burn-down bug |
| S11 | 23–24 | Release (M7/M8) | RC, go/no-go, GA, landing page, kênh hỗ trợ | GA 1.0 |

Capacity: 6 FTE × 10 ngày × 70% focus ≈ 42 ngày-người/sprint. Velocity sẽ được hiệu chỉnh sau S1.
