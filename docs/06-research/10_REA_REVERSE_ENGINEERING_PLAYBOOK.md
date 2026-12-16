# 10 — Playbook dùng REA (Reverse Engineer Anything) khi chỉ có docs/tutorial

| Mục | Nội dung |
|---|---|
| Mục đích | Quy trình "reverse" kiến thức tính năng khi **không có mã nguồn tham khảo**, chỉ có tài liệu/tutorial |
| Công cụ | REA — https://github.com/morluto/rea (MIT) · site https://rea.tools · npm `rea-agents` |
| Chủ sở hữu | Tech Lead (A), Imaging/AI Eng (R), PM/Legal (C) |
| Trạng thái | Draft — cần luật sư xác nhận mục 3 trước khi dùng trên phần mềm bên thứ ba |
| Liên quan | `11-legal/04_IP_CLEAN_ROOM_POLICY.md`, `03_CHINESE_TOOLS.md` |

## 1. REA là gì
REA nối coding agent (Claude Code, Codex, Cursor…) qua **MCP** với các công cụ phân tích: native binary (Hopper/Ghidra/IDA/Kuna), app JavaScript/Electron, .NET assembly, Android, firmware, website, và bản ghi runtime/network. Phân tích chạy **local**, kết quả kèm bằng chứng (code, địa chỉ hàm, phần chưa biết). Cài: chạy `npx rea-agents setup` từ một thư mục tin cậy **bên ngoài** dự án cần phân tích.

**Giới hạn REA tự tuyên bố (DISCLAIMER.md):** chỉ cho phân tích hợp pháp (bảo mật, interoperability, bảo tồn phần mềm, debug/audit phần mềm mình sở hữu hoặc được phép). REA **không hỗ trợ** vượt DRM/license check, hay **sao chép phần mềm độc quyền/tái tạo code và tài sản được bảo hộ**. Người dùng tự chịu trách nhiệm tuân thủ luật và giấy phép.

## 2. Cây quyết định: lấy kiến thức một tính năng từ đâu?
```mermaid
flowchart TD
  A[Cần hiểu tính năng X] --> B{Có mã nguồn mở license tương thích?<br/>darktable GPL, RawTherapee GPL, LibRaw LGPL, lensfun...}
  B -- Có, license cho phép --> C[Đọc source / paper → tự viết lại, ghi nguồn]
  B -- Có nhưng GPL/AGPL --> C2[Chỉ đọc ý tưởng/thuật toán ở mức paper,<br/>không copy code; ghi vào ADR]
  B -- Không, chỉ có docs/tutorial --> D{Có paper/thuật toán công khai tương đương?}
  D -- Có --> C
  D -- Không --> E[Black-box: đo hành vi input→output<br/>trên ảnh test, fit tham số]
  E --> F{Đủ để đặc tả?}
  F -- Có --> G[Viết SPEC hành vi → team implement độc lập]
  F -- Không --> H{Target được phép phân tích?<br/>mục 3}
  H -- Được phép --> I[Dùng REA: phân tích cấu trúc/định dạng/luồng<br/>→ viết SPEC, KHÔNG copy code/asset]
  H -- Không / chưa rõ --> J[Dừng. Hỏi Legal. Tìm hướng khác]
  I --> G
```

## 3. Target nào được / không được dùng REA (đề xuất, chờ Legal duyệt)
| Target | REA? | Lý do |
|---|---|---|
| **Binary/app của chính ta** (LiteRAW build, crash, perf) | ✅ | Phần mềm mình sở hữu |
| **Phần mềm open-source** (darktable, RawTherapee, RapidRAW, ART, digiKam) | ✅ (nhưng ưu tiên đọc source) | Được phép; vẫn tuân thủ license khi dùng ý tưởng (GPL/AGPL → không copy code) |
| **Định dạng file để tương thích** (preset `.xmp` crs:*, `.cube`, `.dcp`, sidecar, `.lrtemplate`) | ✅ với **file mẫu**, ưu tiên tài liệu công khai (XMP spec, DNG spec của Adobe đã công bố) | Interoperability — nhiều quốc gia cho phép; chỉ đọc định dạng, không đụng code Adobe |
| **Website/web app công khai** (trang preset, web editor) để hiểu luồng/định dạng dữ liệu công khai | ⚠️ đọc ToS trước | Không vượt auth/bot protection, không thu dữ liệu cá nhân |
| **Plugin/app thương mại có EULA cấm reverse** (Photoshop, Lightroom, Camera Raw, DR5, Portraiture, Retouch4me, 像素蛋糕, 美图) | ❌ phân tích binary/code. ✅ chỉ **black-box** (dùng bản có license hợp lệ, đo kết quả trên ảnh của ta) | EULA + REA disclaimer + chính sách clean-room |
| **Bản crack / "汉化版" / "白金版"** | ❌ tuyệt đối | Vi phạm bản quyền, rủi ro mã độc |
| Cơ chế license/DRM của bất kỳ phần mềm nào | ❌ | REA không hỗ trợ; vi phạm pháp luật |

> ⚠️ Pháp lý cần xác minh: quy định về dịch ngược tại Việt Nam (Luật SHTT, ngoại lệ tương thích chương trình máy tính) và điều khoản EULA cụ thể của từng phần mềm. Ghi vào `01-pm/05_RISK_BLOCKER_REGISTER.md` (RISK-012).

## 4. Quy trình clean-room 2 nhóm khi dùng REA
1. **Nhóm Phân tích (Analyst)** — chạy REA hoặc black-box, chỉ xuất **SPEC hành vi**: input, output, công thức toán, tham số, ví dụ ảnh test do ta chụp, độ chính xác đo được. **Không** dán code/pseudo-code dịch ngược, không xuất asset (LUT, model, preset) của bên thứ ba.
2. **Legal/PM review** SPEC (checklist mục 6).
3. **Nhóm Triển khai (Implementer)** — không xem output REA thô, chỉ đọc SPEC đã duyệt + paper công khai → viết code mới.
4. Lưu hồ sơ: `research/rea-cases/<case-id>/` gồm câu hỏi, target + căn cứ được phép, log REA (lưu nội bộ, không phân phối), SPEC, quyết định Legal.

## 5. Ứng dụng cụ thể trong dự án
| Case | Câu hỏi | Phương pháp | Đầu ra |
|---|---|---|---|
| REA-01 | Ánh xạ trường `crs:*` trong preset `.xmp` Lightroom/ACR → tham số nội bộ | Tài liệu XMP công khai + file preset mẫu tự tạo bằng LR có license; REA chỉ cho parser của **chính ta** khi debug | Bảng mapping trong `04-architecture/06_DATA_MODEL_FORMATS.md` |
| REA-02 | Process Version / đường cong tone của slider Highlights/Shadows LR | **Black-box**: ảnh bậc xám tổng hợp + chart màu, quét từng slider, fit hàm | SPEC đường cong "tương tự cảm giác LR" |
| REA-03 | Hành vi "一键磨皮" (DR5/Portraiture): mức mịn, giữ texture | **Black-box** trên ảnh chân dung test có model release; đo texture loss, ΔE da | SPEC độ mịn 3 mức + guardrail |
| REA-04 | Batch theo nhóm người của 像素蛋糕 | Black-box UX (quan sát luồng), không phân tích binary | User flow + FR |
| REA-05 | Thuật toán film emulation trong darktable/RapidRAW/spektrafilm | Đọc source (GPL/AGPL → chỉ học ý tưởng) | ADR + SPEC |
| REA-06 | Crash/perf của LiteRAW trên GPU lạ | REA trên binary của ta + minidump | Fix |
| REA-07 | Luồng tải preset trên các web bán preset (định dạng gói) | Chỉ trang công khai, tuân ToS | Định dạng import |

## 6. Checklist duyệt SPEC (Legal/PM)
- [ ] Target thuộc nhóm ✅ ở mục 3, có căn cứ ghi rõ
- [ ] SPEC không chứa code/pseudo-code dịch ngược, chuỗi, hằng số "ma thuật" sao chép, asset bên thứ ba
- [ ] Mọi công thức có thể giải thích bằng nguyên lý/paper công khai hoặc đo đạc của ta
- [ ] Ảnh test là của ta / CC0 / có model release
- [ ] Người implement không tiếp cận log REA thô

## 7. Thiết lập kỹ thuật
- Cài trên **máy phân tích riêng** (Windows hoặc VM), không phải máy build release. `npx rea-agents setup` → chọn agent → (tuỳ chọn) Ghidra (miễn phí).
- Không đưa dữ liệu khách hàng/ảnh cá nhân vào phiên REA.
- Lưu ý: container cloud hiện tại không có target Windows/Hopper → REA chạy trên máy của team.
