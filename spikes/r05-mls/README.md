# Spike T-R05-02 — MLS similarity, rigid và TPS cho liquify khuôn mặt

So sánh phương pháp, mật độ lưới (33²/65²/129²) và ε theo `SPEC-R05/contracts/{warp-math,liquify-models}.md`. Kết quả: `specs/features/SPEC-R05-face-liquify/verification.md` §3; đề xuất đổi cấu hình: `specs/changes/CHG-0093-r05-warp-field/proposal.md`.

```bash
cargo test --release --manifest-path spikes/r05-mls/Cargo.toml
# Mọi bảng số (khoảng 1 phút, 15 luồng; phần đo thời gian chạy một luồng):
cargo run --release --manifest-path spikes/r05-mls/Cargo.toml -- report
# Ảnh bàn cờ sau warp của mặt chuẩn, mỗi trường hợp × mỗi phương pháp:
cargo run --release --manifest-path spikes/r05-mls/Cargo.toml -- grid <thư-mục>
```

30 mặt sinh tất định từ `canonical_face_model.obj` (mặt 0 giữ nguyên; các mặt khác đổi tỉ lệ, yaw ≤ 30°, pitch ≤ 15°, roll ≤ 40°, phối cảnh; mặt lẻ có nhiễu landmark ≤ 0,15 % W). Mỗi mặt chạy 17 slider đơn ở ±100 và 3 tổ hợp. Đơn vị px tính ở `face_w` = 1500.

Giới hạn: repo chưa có ảnh chân dung có model release (BLK-002) nên chưa đo trên ảnh thật. Landmark là phép chiếu của một mô hình 3D, không phải đầu ra của M03. Spike không đo GPU, `id_drift` hay `protect_lines`.
