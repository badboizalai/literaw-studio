---
id: CHG-0065
title: Duyệt SPEC-U08-batch-sync-group-queue (đóng câu hỏi mở, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U08-batch-sync-group-queue
status: Approved
owner: Tech Lead
---
# CHG-0065 — Duyệt SPEC-U08-batch-sync-group-queue (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0053`). Đóng bảy câu hỏi còn mở; Q-U08-02, -07, -09 đã đóng ở CHG-008. `spec.md`, `plan.md` lên v0.3 `Approved`, `tasks.md` `Active`. Phạm vi: hoàn tất v1, không thêm tính năng. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt sync sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q-U08-01** (nhóm mặc định) | WB có tích mặc định, cùng tone/color/look/detail/effects/optics. `crop_aspect`, `crop`, `masks`, `retouch`, `liquify` không tích. | DEC-105, guide 10 bước 3 |
| **Q-U08-03** (tự đồng bộ) | Lan giá trị tuyệt đối. Không lan retouch. | DEC-107; retouch phải phân tích mặt từng ảnh ở nền |
| **Q-U08-04** (model embedding) | Không có ở v1. FR-137 hoãn v1.x: cờ tắt, mục ẩn, không command `face_*`, không `faces.db`. | Q-15, REQ-M02-26, RISK-004 |
| **Q-U08-05** (dữ liệu sinh trắc) | Không phát sinh ở v1. **Chưa có ý kiến Legal**; Q-14 vẫn là điều kiện trước khi bật ở v1.x. | BLK-011, RISK-013 |
| **Q-U08-06** (chỉ số gom nhóm) | BCubed F1 ≥ 0,90; bộ FACE-GROUP-300 chỉ thu thập ở v1.x. | DEC-109 |
| **Q-U08-08** (số job xuất) | 1 trên mọi máy. | DEC-110, FR-147, hằng đã merge `DEFAULT_MAX_CONCURRENT_EXPORTS` |
| **Q-U08-10** (khớp phơi sáng/WB) | Công thức DEC-150, chỉ trọng số tâm, giải WB trước rồi ΔEV, luôn đo bằng đường CPU. Ra ngoài biên thì bỏ qua ảnh, không kẹp. | DEC-150; M03 không có mask chủ thể |

**Hoãn v1.x:** nhóm theo người (T-U08-09…12, trạng thái `Deferred`); retouch nhiều nhóm người trong một lệnh; liquify giữa các ảnh có từ hai mặt; 2 job xuất đồng thời; hoàn tác lô sau khi mở lại app; chép mask gắn `face_ref`.

## 2. Quyết định khác khi đối chiếu

- **Liquify giữa hai ảnh:** bản nháp ghép mặt bằng `faceId` của M03, nhưng `faceId` là mã vị trí trong một ảnh, không phải danh tính. v1 chỉ áp khi cả hai ảnh có đúng một mặt liên quan; còn lại bỏ nhóm liquify và báo. Hẹp hơn DEC-106, đúng Hiến chương 7.4.
- **Retouch theo nhóm (FR-138):** một hệ số Amount mỗi lô cho tập ảnh đang chọn, thay cho nhiều nhóm người trong một lệnh.
- **Mask:** mask cọ của ảnh đích luôn được giữ. Bản nháp không nói rõ, thay cả mảng `masks` sẽ xóa nét cọ của người dùng.
- **Bỏ qua theo nhóm:** một nhóm không áp được (crop khác hướng, không có mặt) không còn làm mất các nhóm khác của ảnh đó.
- **Hàng đợi bền chỉ gồm `export.batch`.** Đồng bộ ngắn, mỗi ảnh đã nguyên tử, chạy lại cho cùng kết quả.
- **Thứ tự task:** chép/dán/đồng bộ, tự đồng bộ, khớp và hàng đợi không còn chờ R0x hay nhóm theo người. Thêm T-U08-18 (liquify) tách khỏi T-U08-08 (retouch).

## 3. Đồng bộ với mã đã merge và spec Approved

- **Vị trí mã:** `literaw-pipeline` không tồn tại; đặt ở `crates/literaw-app/src/batch/` theo đồ thị crate.
- **Nhóm path:** theo `literaw_preset::rule_of` (vd. `profile.*` thuộc `color`, không phải `look`; không có `rays`/`leak`). Thêm `tone.method`, `exposure.hl_reconstruct`, `ai.*` vào danh sách không chép. `CopyGroup::Retouch` là `retouch.layers`, khác `retouch_recipe` của L01.
- **P13:** dùng `apply_batch_patch`/`undo_batch` đã merge. Entry của mọi lô có `label_key = common.history.paste_settings` (REQ-P13-41), nên bỏ `match_exposure_wb` và `sync_batch`.
- **F04:** `jobId` dạng `j_<16 base32>` (bản nháp ghi ULID 26 ký tự); `imageId` = `i` + 32 hex; `batchId` = `jobId`; kiểu hàng đợi dùng lại `ipc/jobs.rs`; `position` đếm từ 0; `E_CONSENT_REQUIRED`, `E_INVALID_STATE` đã có.
- **Giới hạn payload:** ≤ 1 500 ảnh mỗi lệnh; `SyncReport` cắt danh sách ở 100 dòng nhưng giữ đủ số đếm; `job://queue-changed` không mang `errors`; bản chụp tham số không đi qua WebView.
- **P12:** `queue.json` thêm `seq` để tên tệp `{seq}` không đổi khi tiếp tục sau crash.
- **U01/i18n:** `actionId` là `edit.copy_settings`, `edit.paste_settings`, `edit.sync`; dùng lại tool-leaf `batch.copy.paste`, `batch.sync.settings`, `batch.match.exposure`.
- **R06:** nguồn là `LimitSource::Sync`.

## 4. Rủi ro còn lại

1. **R01–R06 còn `Draft`:** T-U08-08/-18 chờ chúng; kiểu lớp đổi thì phải mở CHG sửa `copy-groups.md`. T-U08-15 (kiểm chứng cuối) vì vậy cũng chờ.
2. **Chưa đo:** khớp 200 ảnh ≤ 20 s gồm giải mã RAW, mean L\* ≤ 2, và chênh p95 ≤ 2 ms khi tự đồng bộ. Không đạt thì mở CHG.
3. **`lib_undo` chưa có trong mã:** T-U02-09 đã Done nhưng mới có `UndoStack`, chưa có command `lib_undo`/`lib_redo`. Nút hoàn tác trên toast của U08 không phụ thuộc; `Ctrl+Z` chung với thao tác thư viện cần U02 bổ sung.
4. **Đợt sync tài liệu:** 05_API_CONTRACTS §10 (kiểu trả về của `batch_*`, `face_*` hoãn), 06_DATA_MODEL §6.2/§7 (`queue.json` dùng `schema_version`; hai khóa `batch.*` không dùng ở v1), DEC-106/-107/-110/-150, `docs/08-qa` (TC-*-BAT, BATCH-200, BATCH-MATCH-20), `04_SPEC_MAP`, `specs/README.md`.
