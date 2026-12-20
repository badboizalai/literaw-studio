# SUMMARY — ma trận GPU SPEC-F03 (T-F03-07, sinh tự động)

Nguồn: `results/**/*.json`. Số đo chỉ từ máy thật đã chạy; ô không có dữ liệu ghi `-`.

## Trạng thái ma trận (plan §2.3)

Chỉ có một host Windows (RTX 5070 Ti + AMD Radeon iGPU, Win11 26H2). Các ô dưới đây đánh giá theo máy thật đã đo; không có số nào được suy diễn cho máy chưa đo.

| Máy (plan §2.3) | Phần cứng thực tế | OS | O1 ORT+DML | O2 WinML | O3 ORT CPU | O4 tract | Ghi chú |
|---|---|---|---|---|---|---|---|
| M-I (Intel iGPU) | — | — | không đo | không đo | không đo | không đo | BLK-007: chưa có máy |
| M-B (GTX 1650) | — | — | không đo | không đo | không đo | không đo | BLK-007: chưa có máy |
| M-A (RTX 3060, Tier A) | **proxy: RTX 5070 Ti** (`WIN-RTX5070TI`) | Win11 26H2 | ✔ fp32, fp16 | ✔ fp32, fp16 (T-F03-07) | ✔ fp32 (t1, t4); fp16 chỉ WSL | không chạy trên Windows | Không phải RTX 3060: kết quả chỉ là tham chiếu cho Tier A, không thay thế số M-A |
| M-R (AMD RX / 680M) | **proxy: AMD Radeon iGPU** (ghi nhãn `M-R` trong JSON cũ) | Win11 26H2 | ✔ fp32, fp16 | không đo | không đo | không đo | Không phải RX 6600 / 680M; nhãn `M-R` trong JSON là nhãn cũ |
| M-10 (Win10 22H2) | — | — | không đo | không đo | không đo | không đo | BLK-007: chưa có máy Win10 22H2; O2 Win10 chưa kiểm |
| CI (`windows-latest`, WARP + CPU) | xem T-F03-06 (artifact `ci-smoke`) | — | WARP fallback (`O1-win-warp`) | — | — | — | Không nằm trong `results/` của task này |
| WSL (dev) | Intel Xeon, CPU | Linux | fallback CPU | — | ✔ | ✔ | tham khảo |

Lưu ý:
- Số O2 WinML của RTX 5070 Ti được đo lại ở T-F03-07 bằng `spike-ai-bench --backend winml` (JSON định dạng ma trận). Trước đó chỉ có số trong `WINML_NOTES.md` (T-F03-05), không có JSON.
- fp16 không đạt parity gate trên selfie `others` (IoU 0,9465 < 0,97) ở cả O1 và O2 trên RTX và AMD. Đây là dữ liệu bất thường theo máy/precision cần đưa vào blocklist đề xuất (xem T-F03-08).
- `face_detector` fp16 có max-abs 14,8 (cả O1 và O2 RTX): cũng là bất thường cần ghi nhận.
- Không có crash/NaN (`nonfinite` = 0 ở mọi bản ghi).

## Môi trường theo máy

- **M-R**: GPU AMD Radeon(TM) Graphics, driver 32.0.21045.35002, OS 26300.10251 (26H2), DirectML 1.15.4, ORT ORT Build Info: git-branch=HEAD, git-commit-id=2d924974ef, build type=RelWithDebInfo, ort crate 2.0.0-rc.15, CPU AMD Ryzen 9 9950X3D 16-Core Processor
- **WIN-RTX5070TI**: GPU NVIDIA GeForce RTX 5070 Ti, driver 32.0.16.2124, OS 26300.10251 (26H2), DirectML 1.15.4, ORT ORT Build Info: git-branch=HEAD, git-commit-id=2d924974ef, build type=RelWithDebInfo, ort crate 2.0.0-rc.15, CPU AMD Ryzen 9 9950X3D 16-Core Processor
- **WSL**: GPU none (CPU-only Linux sandbox), driver n/a, OS 6.18.44-fc-v2641, DirectML -, ORT ORT Build Info: git-branch=HEAD, git-commit-id=2d924974ef, build type=Release, ort crate 2.0.0-rc.15, CPU Intel(R) Xeon(R) Processor @ 2.10GHz

## Bảng kết quả

| Máy | Backend | Prec | Model | Provider | warm p50 (ms) | warm p95 (ms) | VRAM Δ (MB) | max-abs | NME/IOD | IoU min | nonfinite | fallback | trạng thái | file |
|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| M-R | O1-ort-directml | fp16 | face_detector | DmlExecutionProvider | 1.069 | 1.128 | 123.4 | 64.8 | - | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp16.json |
| M-R | O1-ort-directml | fp16 | face_landmarks | DmlExecutionProvider | 6.224 | 6.363 | 123.4 | 0.2127 | 0.0009575 | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp16.json |
| M-R | O1-ort-directml | fp16 | selfie_multiclass_256 | DmlExecutionProvider | 40.253 | 41.653 | 123.4 | 0.2081 | - | 0.9396 | 0 | no | ok | win-host/O1-amd-igpu-dml-fp16.json |
| M-R | O1-ort-directml | fp16 | face_pipeline | DmlExecutionProvider | 9.034 | 10.087 | 123.4 | - | 0.0182 | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp16.json |
| M-R | O1-ort-directml | fp32 | face_detector | DmlExecutionProvider | 1.142 | 1.196 | 213.8 | 0.005127 | - | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp32.json |
| M-R | O1-ort-directml | fp32 | face_landmarks | DmlExecutionProvider | 6.870 | 7.332 | 213.8 | 0.0001984 | 6.574e-07 | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp32.json |
| M-R | O1-ort-directml | fp32 | selfie_multiclass_256 | DmlExecutionProvider | 44.272 | 45.722 | 213.8 | 6.849e-05 | - | 0.9999 | 0 | no | ok | win-host/O1-amd-igpu-dml-fp32.json |
| M-R | O1-ort-directml | fp32 | face_pipeline | DmlExecutionProvider | 9.749 | 10.571 | 213.8 | - | 0.01823 | - | 0 | no | ok | win-host/O1-amd-igpu-dml-fp32.json |
| WIN-RTX5070TI | O1-ort-directml | fp16 | face_detector | DmlExecutionProvider | 0.301 | 0.575 | 206.2 | 14.8 | - | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp16.json |
| WIN-RTX5070TI | O1-ort-directml | fp16 | face_landmarks | DmlExecutionProvider | 0.719 | 1.029 | 206.2 | 0.2325 | 0.001231 | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp16.json |
| WIN-RTX5070TI | O1-ort-directml | fp16 | selfie_multiclass_256 | DmlExecutionProvider | 1.425 | 1.581 | 206.2 | 0.182 | - | 0.9465 | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp16.json |
| WIN-RTX5070TI | O1-ort-directml | fp16 | face_pipeline | DmlExecutionProvider | 2.834 | 3.327 | 206.2 | - | 0.01879 | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp16.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_detector | DmlExecutionProvider | 0.334 | 0.451 | 301.0 | 0.006104 | - | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp32.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_landmarks | DmlExecutionProvider | 0.678 | 0.917 | 301.0 | 0.0002441 | 7.444e-07 | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp32.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | selfie_multiclass_256 | DmlExecutionProvider | 2.106 | 2.303 | 301.0 | 7.141e-05 | - | 0.9999 | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp32.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_pipeline | DmlExecutionProvider | 2.840 | 3.085 | 301.0 | - | 0.01823 | - | 0 | no | ok | win-host/O1-rtx5070ti-dml-fp32.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_detector | CPUExecutionProvider | 0.713 | 0.857 | 0.0 | 0.01025 | - | - | 0 | yes | ok | win-host/O1-win-forcefail-fallback-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_landmarks | CPUExecutionProvider | 5.727 | 5.993 | 0.0 | 0.0002289 | 6.712e-07 | - | 0 | yes | ok | win-host/O1-win-forcefail-fallback-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 36.772 | 38.483 | 0.0 | 5.627e-05 | - | 0.9999 | 0 | yes | ok | win-host/O1-win-forcefail-fallback-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml | fp32 | face_pipeline | CPUExecutionProvider | 8.568 | 8.884 | 0.0 | - | 0.01823 | - | 0 | yes | ok | win-host/O1-win-forcefail-fallback-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml-warp | fp32 | face_detector | CPUExecutionProvider | 0.714 | 0.880 | 0.0 | 0.01025 | - | - | 0 | yes | ok | win-host/O1-win-warp-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml-warp | fp32 | face_landmarks | CPUExecutionProvider | 5.783 | 7.151 | 0.0 | 0.0002289 | 6.712e-07 | - | 0 | yes | ok | win-host/O1-win-warp-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml-warp | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 36.901 | 37.992 | 0.0 | 5.627e-05 | - | 0.9999 | 0 | yes | ok | win-host/O1-win-warp-fp32-t1.json |
| WIN-RTX5070TI | O1-ort-directml-warp | fp32 | face_pipeline | CPUExecutionProvider | 8.375 | 9.303 | 0.0 | - | 0.01823 | - | 0 | yes | ok | win-host/O1-win-warp-fp32-t1.json |
| WIN-RTX5070TI | O2-winml | fp16 | face_detector | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 0.328 | 0.438 | 206.2 | 14.8 | - | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp16.json |
| WIN-RTX5070TI | O2-winml | fp16 | face_landmarks | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 0.752 | 0.813 | 206.2 | 0.2325 | 0.001231 | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp16.json |
| WIN-RTX5070TI | O2-winml | fp16 | selfie_multiclass_256 | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 1.796 | 1.979 | 206.2 | 0.182 | - | 0.9465 | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp16.json |
| WIN-RTX5070TI | O2-winml | fp16 | face_pipeline | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 2.826 | 3.340 | 206.2 | - | 0.01879 | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp16.json |
| WIN-RTX5070TI | O2-winml | fp32 | face_detector | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 0.351 | 0.422 | 301.0 | 0.006104 | - | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp32.json |
| WIN-RTX5070TI | O2-winml | fp32 | face_landmarks | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 0.725 | 0.772 | 301.0 | 0.0002441 | 7.444e-07 | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp32.json |
| WIN-RTX5070TI | O2-winml | fp32 | selfie_multiclass_256 | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 2.978 | 3.242 | 301.0 | 7.141e-05 | - | 0.9999 | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp32.json |
| WIN-RTX5070TI | O2-winml | fp32 | face_pipeline | WinML-DirectXHighPerformance (DirectML: NVIDIA GeForce RTX 5070 Ti) | 3.134 | 3.445 | 301.0 | - | 0.01823 | - | 0 | no | ok | win-host/O2-rtx5070ti-winml-fp32.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_detector | CPUExecutionProvider | 0.739 | 0.968 | - | 0.01025 | - | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t1.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_landmarks | CPUExecutionProvider | 8.649 | 8.872 | - | 0.0002289 | 6.712e-07 | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t1.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 37.301 | 39.750 | - | 5.627e-05 | - | 0.9999 | 0 | no | ok | win-host/O3-win-cpu-fp32-t1.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_pipeline | CPUExecutionProvider | 8.425 | 9.018 | - | - | 0.01823 | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t1.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_detector | CPUExecutionProvider | 0.687 | 0.956 | - | 0.01025 | - | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t4.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_landmarks | CPUExecutionProvider | 5.105 | 7.059 | - | 0.0002289 | 6.712e-07 | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t4.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 22.034 | 23.494 | - | 5.627e-05 | - | 0.9999 | 0 | no | ok | win-host/O3-win-cpu-fp32-t4.json |
| WIN-RTX5070TI | O3-ort-cpu | fp32 | face_pipeline | CPUExecutionProvider | 9.748 | 10.187 | - | - | 0.01823 | - | 0 | no | ok | win-host/O3-win-cpu-fp32-t4.json |
| WSL | O1-ort-directml | fp32 | face_detector | CPUExecutionProvider | 1.715 | 1.912 | - | 0.01025 | - | - | 0 | yes | ok | wsl-cpu/O1-forcefail-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | face_landmarks | CPUExecutionProvider | 10.976 | 11.622 | - | 0.0002289 | 6.712e-07 | - | 0 | yes | ok | wsl-cpu/O1-forcefail-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 88.929 | 109.730 | - | 5.627e-05 | - | 0.9999 | 0 | yes | ok | wsl-cpu/O1-forcefail-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | face_pipeline | CPUExecutionProvider | 16.494 | 17.918 | - | - | 0.01823 | - | 0 | yes | ok | wsl-cpu/O1-forcefail-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | face_detector | CPUExecutionProvider | 1.749 | 2.016 | - | 0.01025 | - | - | 0 | yes | ok | wsl-cpu/O1-nofeature-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | face_landmarks | CPUExecutionProvider | 11.601 | 14.095 | - | 0.0002289 | 6.712e-07 | - | 0 | yes | ok | wsl-cpu/O1-nofeature-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 82.142 | 89.698 | - | 5.627e-05 | - | 0.9999 | 0 | yes | ok | wsl-cpu/O1-nofeature-fallback-fp32-t1.json |
| WSL | O1-ort-directml | fp32 | face_pipeline | CPUExecutionProvider | 17.108 | 17.915 | - | - | 0.01823 | - | 0 | yes | ok | wsl-cpu/O1-nofeature-fallback-fp32-t1.json |
| WSL | O3-ort-cpu | fp16 | face_detector | CPUExecutionProvider | 2.508 | 2.803 | - | 1.529 | - | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp16-t1.json |
| WSL | O3-ort-cpu | fp16 | face_landmarks | CPUExecutionProvider | 19.366 | 23.857 | - | 0.06569 | 0.0004791 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp16-t1.json |
| WSL | O3-ort-cpu | fp16 | selfie_multiclass_256 | CPUExecutionProvider | 95.839 | 130.286 | - | 0.1083 | - | 0.9785 | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp16-t1.json |
| WSL | O3-ort-cpu | fp16 | face_pipeline | CPUExecutionProvider | 24.467 | 29.677 | - | - | 0.01822 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp16-t1.json |
| WSL | O3-ort-cpu | fp32 | face_detector | CPUExecutionProvider | 1.778 | 1.981 | - | 0.01025 | - | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t1.json |
| WSL | O3-ort-cpu | fp32 | face_landmarks | CPUExecutionProvider | 11.657 | 13.967 | - | 0.0002289 | 6.712e-07 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t1.json |
| WSL | O3-ort-cpu | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 78.411 | 108.195 | - | 5.627e-05 | - | 0.9999 | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t1.json |
| WSL | O3-ort-cpu | fp32 | face_pipeline | CPUExecutionProvider | 14.163 | 18.776 | - | - | 0.01823 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t1.json |
| WSL | O3-ort-cpu | fp32 | face_detector | CPUExecutionProvider | 1.562 | 1.814 | - | 0.01025 | - | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t4.json |
| WSL | O3-ort-cpu | fp32 | face_landmarks | CPUExecutionProvider | 10.008 | 11.026 | - | 0.0002289 | 6.712e-07 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t4.json |
| WSL | O3-ort-cpu | fp32 | selfie_multiclass_256 | CPUExecutionProvider | 43.278 | 52.684 | - | 5.627e-05 | - | 0.9999 | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t4.json |
| WSL | O3-ort-cpu | fp32 | face_pipeline | CPUExecutionProvider | 28.428 | 41.152 | - | - | 0.01823 | - | 0 | no | ok | wsl-cpu/O3-ort-cpu-fp32-t4.json |
| WSL | O4-tract | fp32 | face_detector | tract-cpu | 3.313 | 3.966 | - | 0.005371 | - | - | 0 | no | ok | wsl-cpu/O4-tract-fp32.json |
| WSL | O4-tract | fp32 | face_landmarks | tract-cpu | 21.784 | 22.712 | - | 0.0002594 | 7.505e-07 | - | 0 | no | ok | wsl-cpu/O4-tract-fp32.json |
| WSL | O4-tract | fp32 | selfie_multiclass_256 | tract-cpu | 218.483 | 249.455 | - | 5.764e-05 | - | 0.9999 | 0 | no | ok | wsl-cpu/O4-tract-fp32.json |
| WSL | O4-tract | fp32 | face_pipeline | tract-cpu | 29.651 | 32.852 | - | - | 0.01823 | - | 0 | no | ok | wsl-cpu/O4-tract-fp32.json |
