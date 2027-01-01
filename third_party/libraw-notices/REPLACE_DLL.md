# Replacing `libraw.dll` (LGPL-2.1-only)

LiteRAW Studio dynamically links to `libraw.dll` (LibRaw **0.22.3**, commit
`cf02d66eb5c19d4e46df7aee0582e47a4918509a`) under **LGPL-2.1-only**. Under
LGPL-2.1 §6, you are free to replace `libraw.dll` with your own modified or
rebuilt ABI-compatible version.

## 1. Build requirements (Windows x64)

Build LibRaw 0.22.3 as a shared library (`libraw.dll`) for `x86_64-pc-windows-msvc`
using the corresponding source archive (see `SOURCE-OFFER.txt`) and the CMake
wrapper in `tools/libraw-cmake/`:

```powershell
cmake -S tools/libraw-cmake -B build-libraw `
  -G "Visual Studio 17 2022" -A x64 `
  -DBUILD_SHARED_LIBS=ON `
  -DUSE_ZLIB=1 `
  -DUSE_JPEG=1
cmake --build build-libraw --config Release
```

Notes:
- Keep the C API ABI compatible with LibRaw 0.22.3 (`libraw.dll` exports).
- Do not enable GPL demosaic packs or OpenMP unless you also provide any
  additional runtime DLLs required by your build.
- `libraw.dll` links dynamically to `libz.dll` and `jpeg62.dll`, which are
  already located in the LiteRAW Studio installation directory.

## 2. Replace the DLL

1. Close LiteRAW Studio completely.
2. Open the LiteRAW Studio installation folder (or the portable folder) where
   `literaw-studio.exe` and `libraw.dll` are located.
3. Back up the existing `libraw.dll` (for example, rename it to `libraw.dll.bak`).
4. Copy your rebuilt `libraw.dll` into the same folder.
5. Start LiteRAW Studio and open a RAW image to verify decoding works.

## 3. LGPL-2.1 §6 Notice

Nothing in the LiteRAW Studio End User License Agreement prohibits reverse
engineering or modification solely for debugging your modifications to
`libraw.dll`, as required by LGPL-2.1 §6.
