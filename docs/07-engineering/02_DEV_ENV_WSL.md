# 02 — Môi trường dev trên WSL Ubuntu 24.04

- **Mục đích:** Hướng dẫn từng bước dựng môi trường phát triển, build và kiểm thử, cùng troubleshooting.
- **Phạm vi:** Máy dev Windows 11 + WSL2 Ubuntu 24.04. Release `.exe` chính thức build ở CI (ADR-009).
- **Chủ sở hữu:** Tech Lead / QA-Release
- **Trạng thái:** Draft
- **Liên kết:** [ADR-009](../04-architecture/adr/ADR-009-nsis-github-actions.md), [01_REPO_STRUCTURE](01_REPO_STRUCTURE.md)

> Mỗi lệnh nằm trong một khối riêng để copy-paste. Chạy trong terminal WSL (Ubuntu 24.04) trừ khi ghi "PowerShell".

## 0. Yêu cầu
- Windows 11 22H2+ (khuyến nghị) hoặc Windows 10 21H2+ với WSL2; GPU driver Windows mới (NVIDIA ≥ 535, AMD Adrenalin, Intel ≥ 31.0.101.xxxx) hỗ trợ WSLg/Vulkan; RAM ≥ 16 GB; ổ trống ≥ 40 GB.
- Cho WSL: giữ repo **trong filesystem Linux** (`~/work/literaw`), không dùng `/mnt/c` (chậm 5–10 lần).

PowerShell (admin), nếu chưa có WSL:
```powershell
wsl --install -d Ubuntu-24.04
```
```powershell
wsl --update
```
`%UserProfile%\.wslconfig` (giới hạn RAM để không ngốn máy):
```ini
[wsl2]
memory=12GB
processors=8
swap=8GB
```
```powershell
wsl --shutdown
```

## 1. Gói hệ thống
```bash
sudo apt update && sudo apt -y upgrade
```
```bash
sudo apt install -y build-essential pkg-config curl wget git git-lfs cmake ninja-build clang lld llvm \
  libssl-dev libxml2-dev unzip zip jq python3 python3-pip python3-venv nsis
```
Phụ thuộc Tauri/WebKitGTK (cho bản dev Linux):
```bash
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
  libsoup-3.0-dev libjavascriptcoregtk-4.1-dev patchelf file
```
Thư viện ảnh:
```bash
sudo apt install -y libjpeg-turbo8-dev libtiff-dev libpng-dev libwebp-dev libheif-dev liblcms2-dev \
  libexiv2-dev libgomp1 libjasper-dev liblensfun-dev lensfun-bin
```
(Nếu `libjasper-dev` không có trên 24.04 — bỏ qua; LibRaw sẽ build không JPEG2000.)
```bash
git lfs install
```

## 2. Rust toolchain
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
```
```bash
source "$HOME/.cargo/env"
```
Trong repo, `rust-toolchain.toml` tự cài đúng phiên bản. Thêm target và công cụ:
```bash
rustup target add x86_64-pc-windows-msvc
```
```bash
cargo install --locked cargo-xwin cargo-nextest cargo-deny cargo-audit cargo-about sccache cargo-fuzz tauri-cli@^2
```
Tăng tốc link/biên dịch:
```bash
sudo apt install -y mold
```
`~/.cargo/config.toml`:
```toml
[build]
rustc-wrapper = "sccache"

[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]
```

## 3. Node & pnpm
```bash
curl -fsSL https://fnm.vercel.app/install | bash && source ~/.bashrc
```
```bash
fnm install 22 && fnm default 22
```
```bash
corepack enable && corepack prepare pnpm@9 --activate
```
```bash
node -v && pnpm -v
```

## 4. Clone repo & dependency
```bash
mkdir -p ~/work && cd ~/work && git clone --recurse-submodules <REPO_URL> literaw && cd literaw
```
```bash
git lfs pull
```
```bash
pnpm install --frozen-lockfile
```

## 5. LibRaw
Cách A (khuyến nghị) — submodule build tự động qua `literaw-raw-sys/build.rs` (cc crate):
```bash
git submodule update --init third_party/libraw
```
```bash
cargo build -p literaw-raw-sys
```
Cách B — dùng LibRaw hệ thống (nhanh hơn khi dev), `LIBRAW_NO_VENDOR=1`:
```bash
sudo apt install -y libraw-dev
```
```bash
LIBRAW_NO_VENDOR=1 cargo build -p literaw-raw-sys
```
Kiểm tra bằng 1 RAW mẫu:
```bash
cargo run -p literaw-raw --example dump_meta -- testdata/raw/sample.RAF
```

## 6. GPU/Vulkan cho wgpu trong WSL
WSLg không phơi DX12 trực tiếp cho wgpu; hai đường:
**(a) Vulkan qua Mesa `dzn` (Vulkan→D3D12, dùng GPU thật):**
```bash
sudo apt install -y mesa-vulkan-drivers vulkan-tools libvulkan1
```
```bash
vulkaninfo --summary | head -40
```
Kỳ vọng thấy thiết bị `Microsoft Direct3D12 (<GPU của bạn>)` (dzn). Nếu thiếu: cập nhật driver Windows + `wsl --update`. Ép dùng:
```bash
export MESA_D3D12_DEFAULT_ADAPTER_NAME="NVIDIA"   # hoặc AMD/Intel
```
**(b) Software `lavapipe` (CPU, dùng cho CI/golden):**
```bash
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json
```
Chọn backend wgpu và kiểm tra:
```bash
WGPU_BACKEND=vulkan cargo run -p literaw-gpu --example adapter_info
```
(NVIDIA CUDA trong WSL không cần cho dự án. Với driver NVIDIA Windows, `/usr/lib/wsl/lib` chứa `libcuda`; Vulkan NVIDIA native trong WSL chưa ổn định → ưu tiên dzn.)

## 7. Chạy app dev (Linux/WSLg)
```bash
pnpm tauri dev
```
- Cửa sổ hiển thị qua WSLg (WebKitGTK). Lưu ý: engine khác WebView2 → **luôn xác nhận UI/preview trên Windows** (bản build CI hoặc xwin) trước khi merge thay đổi liên quan canvas/CSS.
- Biến hữu ích: `RUST_LOG=literaw=debug`, `WEBKIT_DISABLE_COMPOSITING_MODE=1` (nếu trắng màn hình), `GDK_BACKEND=x11`.
Chỉ core + test, không UI:
```bash
cargo nextest run --workspace --exclude literaw-app
```
UI riêng:
```bash
pnpm --filter ui dev
```
```bash
pnpm --filter ui test
```

## 8. Build `.exe` trong WSL (cross, dev smoke)
```bash
cargo xwin build --release --target x86_64-pc-windows-msvc -p literaw-app
```
Installer NSIS:
```bash
pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
```
Kết quả: `target/x86_64-pc-windows-msvc/release/bundle/nsis/LiteRAW-Studio_<ver>_x64-setup.exe`. Chạy thử trên Windows (đường dẫn `\\wsl$\Ubuntu-24.04\home\<user>\work\literaw\target\…`).
Lưu ý: LibRaw cho MSVC cần clang-cl; nếu lỗi → đặt `LIBRAW_PREBUILT=<đường dẫn libraw.lib+dll>` (prebuilt từ CI artifact `libraw-win-x64`). **Không dùng bản này để phát hành** (không ký, rủi ro ABI).

## 9. Kiểm thử & chất lượng cục bộ
```bash
cargo fmt --all -- --check
```
```bash
cargo clippy --workspace --all-targets -- -D warnings
```
```bash
cargo nextest run --workspace
```
```bash
cargo deny check
```
```bash
pnpm lint && pnpm --filter ui test && pnpm i18n:check
```
Golden image (cần LFS): `cargo nextest run -p literaw-testkit --features golden`. Bench: `cargo bench -p literaw-gpu`.

## 10. ONNX Runtime & model dev
```bash
mkdir -p ~/.cache/literaw-dev/ort && ./tools/release/fetch_ort.sh linux-x64 ~/.cache/literaw-dev/ort
```
```bash
export ORT_DYLIB_PATH=~/.cache/literaw-dev/ort/libonnxruntime.so
```
(Linux dev chỉ chạy CPU EP; DirectML chỉ test trên Windows CI/máy thật.)
```bash
./models/scripts/fetch.sh mediapipe-selfie-multiclass
```

## 11. Troubleshooting
| Triệu chứng | Nguyên nhân | Cách xử lý |
|---|---|---|
| `error: failed to run custom build command for webkit2gtk-sys` | Thiếu `libwebkit2gtk-4.1-dev` (Ubuntu 24.04 chỉ có 4.1) | Cài gói ở §1; không dùng `-4.0` |
| App trắng/không hiển thị trong WSLg | GPU compositing | `WEBKIT_DISABLE_COMPOSITING_MODE=1 pnpm tauri dev` |
| `vulkaninfo` không thấy GPU | dzn chưa nạp / driver Windows cũ | `wsl --update`, cập nhật driver, cài `mesa-vulkan-drivers`; thử `lavapipe` |
| `wgpu: No suitable adapter` | Thiếu ICD | `export VK_ICD_FILENAMES=...lvp_icd...json` hoặc cài mesa-vulkan-drivers |
| Biên dịch LibRaw MSVC lỗi `cl.exe not found` | cargo-xwin chưa cấu hình clang-cl | `sudo apt install clang lld llvm`; hoặc dùng `LIBRAW_PREBUILT` |
| `cargo xwin` tải Windows SDK chậm/ lỗi cert | Mạng/proxy | `XWIN_CACHE_DIR=~/.xwin`; chạy lại; chấp nhận EULA `--accept-license` |
| Build chậm, hết RAM | WSL RAM thấp | Tăng `.wslconfig` memory; `CARGO_BUILD_JOBS=4`; dùng sccache |
| `git lfs` file là con trỏ text | Chưa `git lfs pull` | chạy lại `git lfs pull` |
| ORT `libonnxruntime.so` not found | Chưa đặt `ORT_DYLIB_PATH` | §10 |
| Tauri dev: `libayatana-appindicator` thiếu | | Cài gói ở §1 |
| Chậm khi repo ở `/mnt/c` | Hệ tệp 9P | Di chuyển vào `~/work` |
| NSIS: `makensis not found` | | `sudo apt install nsis` |
| Cửa sổ tauri mờ/độ phân giải thấp trên màn hình HiDPI | WSLg scale | `GDK_SCALE=2` hoặc chỉnh trong `.wslgconfig` |
| Font tiếng Việt vuông trong WSLg | Thiếu font | `sudo apt install fonts-noto fonts-noto-cjk` (app bundle font riêng, chỉ ảnh hưởng dialog hệ thống) |
