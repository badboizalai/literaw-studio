---
id: CHG-0112
title: "SPEC-P13 — Đồng bộ tài liệu với giới hạn sidecar/History đã chốt (DEC-015, AC-P13-08)"
spec: SPEC-P13
status: Draft
owner: Tech Lead
---
# CHG-0112 — Đồng bộ giới hạn sidecar/History với SPEC-P13 v0.4

> Đề xuất của T-P13-18 (Verification + RTM). Không sửa `spec.md`, `plan.md` hay `tasks.md` của SPEC-P13.
> Chờ Tech Lead duyệt trước khi áp dụng. Tài liệu được liệt kê ở mục 2 là phần cần sửa; phần đã áp dụng chỉ được ghi nhận.

## 1. Vấn đề

SPEC-P13 (Approved, v0.4) chốt các quyết định sau trong §9 (Q-P13-01…10) với ghi chú "follow-up". Khi đối chiếu
tài liệu ngày 2027-01-02, phần lớn follow-up đã được áp dụng:

| Q-P13 | Follow-up | Trạng thái kiểm tra |
|---|---|---|
| Q-P13-01 | `01_ARCH` 800 ms → debounce 1 s | Không còn "800 ms" autosave trong `docs/04-architecture/01_*`; FR-153 và NFR-030 đã ghi 1 s. Đã áp dụng. |
| Q-P13-02 | Sửa NFR-030 (≤ 2 s khi kéo, ≤ 1 s sau khi dừng) | `docs/03-requirements/02_NFR.md` NFR-030 đã khớp. Đã áp dụng. |
| Q-P13-03 | `06 §2`: 200 entry → ≥ 1 000 entry, 16 MB, lưu 50 | `06_DATA_MODEL_FORMATS.md` §2 đã khớp. Đã áp dụng. |
| Q-P13-05 | `06 §2`: `history.wb.set` → `common.history.*` | Không còn `history.wb` trong `docs/`. Đã áp dụng. |
| Q-P13-06 | TC-UNIT-SIDE-004: giữ `.bak`, lưu `.corrupt-<ts>` | `docs/08-qa/02_UNIT_TEST_PLAN.md` đã khớp. Đã áp dụng. |
| Q-P13-07 | `06 §1.1`: bỏ tên model trong danh sách ĐỎ | `06 §1.1` không còn tên model CelebAMask/BiSeNet. Đã áp dụng. |
| Q-P13-10 | FR-181: chỉ `<file.ext>.literaw.json` ở MVP | `docs/03-requirements/01_SRS_FUNCTIONAL.md` FR-181 đã khớp. Đã áp dụng. |

Còn lại hai điểm chưa khớp:

1. **DEC-015** (`docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`, dòng 25) vẫn ghi "Debounce 800 ms … đảm bảo đã lưu ≤ 2 s
   **sau thao tác cuối**". SPEC-P13 và NFR-030 ghi debounce 1 s và max-wait 2 s tính **từ thay đổi chưa lưu đầu tiên**.
   Hai cách hiểu "≤ 2 s" khác nhau khi kéo liên tục.
2. **AC-P13-08** (`verification.md` §1): ghi đầu tiên ở t = 2,0 s, khoảng giữa hai lần ghi là 2,1 s khi patch đều 100 ms.
   Mỗi thay đổi vẫn được ghi trong ≤ 2 s kể từ thay đổi chưa lưu đầu tiên, nên không vi phạm spec. Nhưng người đọc có thể
   hiểu "≤ 2 s" là khoảng cách giữa hai lần ghi.

## 2. Đề xuất

- **(a) DEC-015:** đổi thành "Debounce 1 s; max-wait 2 s tính từ thay đổi chưa lưu đầu tiên; ≤ 1 s sau khi dừng
  (SPEC-P13 Q-P13-01/02, NFR-030). Ghi nguyên tử (temp + rename)." Bỏ "800 ms" và "sau thao tác cuối".
- **(b) AC-P13-08:** giữ nguyên nghĩa spec. Ghi trong `verification.md` rằng ràng buộc là độ trễ của từng thay đổi
  (≤ 2 s kể từ thay đổi chưa lưu đầu tiên), không phải khoảng cách giữa hai lần ghi liên tiếp.
- **(c) Không đổi** `spec.md` và các follow-up đã áp dụng ở bảng trên.

## 3. Tác động

- Chỉ tài liệu. Không đổi mã, schema, contract hay test. Không đổi ngân sách hay AC.
- Nếu Tech Lead muốn ràng buộc là khoảng cách giữa hai lần ghi ≤ 2 s, đó là đổi spec (AC-P13-08, NFR-030) và cần CHG riêng
  có đo lại; không làm trong CHG này.

## 4. Kiểm tra

- `./target/release/speclint check specs docs` (cả CHG này và RTM/verification đã cập nhật).
- Sau khi duyệt: tìm `800 ms` trong dòng autosave của `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` phải không còn.

## 5. Quyết định cần Tech Lead

- Chọn (a) hoặc giữ nguyên DEC-015. Mặc định đề xuất: (a).
- Xác nhận cách đọc "≤ 2 s" là độ trễ của từng thay đổi (mục 2b).
