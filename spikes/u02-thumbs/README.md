# u02-thumbs — spike T-U02-01 (SPEC-U02)

Throwaway. `read_dir` timing + embedded JPEG (2560×1706, ~2 MB) → Lanczos3 (`fast_image_resize`) → turbojpeg q85 (1024 + 256) through N child "decoder" processes (framed stdin/stdout; temporary stand-in for ADR-014).

```
cargo run --release -- gen <dir> 10000 24     # 10k tiny files + 24 JPEGs
cargo run --release -- scan <dir>
cargo run --release -- bench <dir> <procs> <count>
```

## Results (WSL2 Ubuntu 24.04, 32 logical cores, ext4 /tmp; JSON from the tool)
| Run | Result |
|---|---|
| scan 10 024 files (ext4, warm) | 10.9 ms |
| bench 1 process, 200 thumbs | 23.2 /s |
| bench 2 processes, 400 thumbs | 46.0 /s |
| bench 4 processes, 400 thumbs | 91.9 /s |

## Caveats
- libjpeg-turbo was built **without SIMD** (no NASM on this box; CMake cache `WITH_SIMD_INT=0`) → decode/encode are pessimistic; Windows build with NASM is expected to be notably faster.
- Test images are noise+gradient (worst-case entropy), not real camera previews.
- NTFS and SMB `read_dir` not measured here (no SMB share; `/mnt/c` is 9p, not representative) → left to Tier B Windows host.
- Each process reads/decodes sequentially with 1 request in flight; IPC overhead (path in, ~90 KB out) is negligible vs ~40 ms/thumb compute.
