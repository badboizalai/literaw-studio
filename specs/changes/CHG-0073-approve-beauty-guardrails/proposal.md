---
id: CHG-0073
title: Duyệt SPEC-R06-beauty-guardrails tại Gate S1/S2
spec: SPEC-R06-beauty-guardrails
status: Approved
owner: Tech Lead
---
# CHG-0073 — Duyệt SPEC-R06-beauty-guardrails

Chủ dự án ủy quyền duyệt Gate S1/S2 theo tiền lệ CHG-0001 (`8dd2b61`). Phạm vi là hoàn tất v1. Spec và plan lên v0.2 `Approved`; front matter tasks là `Active` theo tập trạng thái speclint, cả mười task là `Todo`. Ma trận verification dành cho giai đoạn hiện thực.

## Quyết định Q1–Q11

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| Q1 — G-01 | TRS < 0,9 × TRS_min hoặc smoothing vượt min(70; 1,3 × mặc định ngữ cảnh); mặc định 0 hoặc thiếu dùng ngưỡng 70. G-02 thay G-01 khi TRS tin cậy < 0,15. | DEC-071/088 ưu tiên TRS; không dùng thêm ngưỡng BR-011 cũ. |
| Q2 — G-03 đỏ | > 12 %; cố định qua các ngữ cảnh. | DEC-083; > 15 % nằm ngoài trần tuyệt đối R05. |
| Q3 — G-04 | Giữ đề xuất gộp hàm/mũi/miệng với tổng dịch chuyển của mặt; dùng số đo của R05, báo thành phần vượt nhiều nhất ở mức phát ra. | FR-105, BR-012, 09_BEAUTY §3.2, DEC-080. |
| Q4 — G-12/G-13 | Cả hai bật vàng trong v1; dùng số đo R04 và hình học R05. G-13 có thể cảnh báo khi `Limited::Identity` xuất hiện. Hoãn embedding, mức đỏ G-13 và mức info bổ sung G-12. | Concept Q-13 đã duyệt tại Gate G0, đáp ứng DEC-084; DEC-079/081 và Hiến chương 7.4. |
| Q5 — level | Giữ `graduation`/`aodai` level 1 và `prewedding` level 2; graduation smoothing gốc 25, R01 áp tối đa 20. | DEC-089, BR-009/010 và `LEVEL_CAP` R01. |
| Q6 — sở hữu | R06 sở hữu phần retouch/guardrail của hợp đồng, resolver, ngưỡng và auto-limit. L04 sở hữu 15 profile, loader, UI và dữ liệu. Cung cấp resolver qua Rust; hoãn IPC `ctx_resolve` riêng và giao diện chỉnh/tắt luật. | DEC-085; người dùng v1 dùng mặc định profile và nút Bỏ qua trong phiên. |
| Q7 — Bỏ qua | Bộ nhớ EditSession, hiện lại khi tăng mức hoặc mở phiên mới. Hoãn lưu bền cho đến khi có CHG P13 được duyệt. | Phương án dự phòng của spec; CHG-006/P13 và `SidecarDoc` chưa có `guard.dismissed`. |
| Q8 — danh sách ngữ cảnh | 15 id từ `context_profiles.json` và fallback `none`. Không tạo id/alias từ tên trong danh sách cũ của FR-128/BR-008. | Concept §2/§6, DEC-085, dữ liệu hiện có. |
| Q9 — trường thiếu | Chuẩn hóa `skin_retouch_level`; suy ra ΔL* và cấu hình luật theo bảng; dùng mặc định level của R04. Trường thiếu/sai kiểu dùng fallback, số hữu hạn ngoài dải bị kẹp. | Dùng nguồn nghiên cứu hiện có và hợp đồng loader L04. |
| Q10 — hiệu chỉnh | Giữ G-10 ≥ 10 ảnh đích đủ điều kiện sau áp, G-11 grain > 10, G-06 chroma ≥ 0,02 và trễ đã nêu. Đo ở T-R06-10; sửa ngưỡng khóa qua CHG. | Ngưỡng draft, DEC-031/072 và quy trình BAP. |
| Q11 — hướng dẫn | Thêm anchor `09-preset-va-ngu-canh#canh-bao-lam-dep` trong hai chương vi/en khi làm T-R06-09. | Giữ anchor đề xuất, kiểm trên guide thực theo F05/U06. |

## Đồng bộ hợp đồng và phạm vi v1

- P02 dùng `/retouch/layers` (N15) và `/effects/grain/amount` (N16). M04 cấp mask qua A03/A04; G-06 đọc frame sRGB chuẩn ở ngoài đường tới hạn, theo P04/P11. R06 không thêm node, tham số develop hay đọc trực tiếp RAW. Thao tác dùng tên trường lớp `skin_smooth.params.texture`, `skin_tone.params.amount`, `eye_enhance.params.brighten`, `teeth_whiten.params.amount` và `liquify_face.params.protect_lines`. G-05 dùng `mean_dlab[0]` ở Lab D50, giữ ngưỡng cảnh báo 8/4 và trần hiệu ứng R03 6/4 theo DEC-076.
- L01 chỉ cấp `retouch_recipe` sau Amount. U08 gọi `LimitSource::Sync` theo đích, giữ xác nhận liquify và điều kiện một mặt. G-10 của v1 nối luồng sync U08 (hoãn preset/1-click hàng loạt riêng) và chỉ báo khi đã có đủ ảnh graduation được áp và level cuối ≥ 2; giữ `SyncReport` U08. Auto-limit báo những mục đã kẹp; “Áp đủ mức” áp cho phiên đích với báo cáo còn hiệu lực và giữ trần tuyệt đối. R07 hoãn, nên `liquify_max_pct.body` chỉ là dữ liệu kẹp 0..6 (DEC-118).
- Đường ghi EditSession/P13 dùng một thay đổi từ snapshot hợp lệ và kiểm `paramsVersion` khi commit; giữ các lớp ngoài mục tiêu, lịch sử RFC 6902. Đọc `meta.context_id` đã có. Dùng `sessionId`/camelCase, `faceId` 16 hex M03 ở runtime và giữ `face_ref` kiểu P13 trên object sở hữu.
- IPC thêm trong task hiện thực theo F04 và đồ thị crate; dùng mã lỗi hiện có, key `common.error.*`, event `dev://guard-*`. Nhãn History theo `common.history.guard_*`; tooltip vi/en theo DEC-007/010, chỉ chứa trường tool-leaf hợp lệ theo schema F05. Message ICU ở `common.warning.guard_*` và chuỗi phụ ở `common.guard.*`. Hoãn công tắc toàn app, phím tắt riêng và tùy chỉnh/tắt luật theo ngữ cảnh.
- Task logic thử với fixture theo hợp đồng. T-R06-05 chỉ cung cấp lõi limit để U08 dùng; T-R06-07 nối producer và U08 sau đó, tránh vòng Depends. Test golden dùng `literaw-testkit`, UI theo `ui/src/lib/panels/retouch/`.

## Rủi ro trước phát hành

- R01–R05 và L04 còn Draft. R05 cần căn lại diễn giải cũ về đơn vị `disp_max_pct` với DEC-080. R06 dùng trực tiếp số đo theo hợp đồng, không đổi mẫu số ở tầng cảnh báo.
- Chưa có phép đo Monk/BAP, G-06 và p95 Tier B. T-R06-10 cần ảnh có release (BLK-002); thiếu mẫu hoặc trượt ngưỡng thì chưa qua gate phát hành.
- Đồng bộ sau sẽ cập nhật tài liệu tham chiếu, gồm danh sách FR-128/BR-008 và ngưỡng G-01/G-03 trong nguồn nghiên cứu. CHG này ghi quyết định trong spec và hợp đồng R06.
