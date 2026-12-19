# T-P11-01 — spike đo chuỗi mở ảnh (không merge `main`)

`spike-p11-open <out.json> <raw...>` (env `P11_RUNS`, mặc định 20; unpack tối đa 10). Đo trên mọi GPU không phải CPU (DX12).

Windows: `set LIBRAW_NO_EXTERNAL=1`, `cargo build --release --manifest-path spike/p11-open/Cargo.toml`, thêm thư mục `libraw.dll` vào PATH.
Biến thể OpenMP: build thêm `set CXXFLAGS=/openmp /EHsc` với `CARGO_TARGET_DIR` riêng (không đổi mã repo); 4 luồng: `set OMP_NUM_THREADS=4`.

Mẫu RAW (CC0, raw.pixls.us, không commit): Z6 II và X-T5 theo `testdata/spike-f01/MANIFEST.json` (nhánh `spike/f01-libraw`);
61MP: `data/Sony/ILCE-7RM4/DSC00395.ARW` (sha256 bắt đầu `04918dfe`, không nén) và `DSC00396.ARW` (`3421b919`, nén).

Kết quả thô: `results/{results,results-omp,results-omp4}.json`. Kết luận: `specs/features/SPEC-P11-preview-pyramid-memory/verification.md` §2.
