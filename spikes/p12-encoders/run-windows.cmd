@echo off
rem Run from the repo root on Windows. One pinned libjpeg-turbo (vcpkg) serves LibRaw and turbojpeg.
setlocal
set ROOT=C:\Users\Admin\Project\wt\p12-vcpkg
set VCPKG_ROOT=C:\Users\Admin\tools\vcpkg
%VCPKG_ROOT%\vcpkg.exe install libjpeg-turbo[core,turbojpeg]:x64-windows zlib:x64-windows --classic --recurse --x-install-root=%ROOT% || exit /b 1
git submodule update --init third_party/libraw || exit /b 1
set PREFIX=%ROOT%\x64-windows
set CMAKE_PREFIX_PATH=%PREFIX%
set TURBOJPEG_SOURCE=explicit
set TURBOJPEG_SHARED=1
set TURBOJPEG_LIB_DIR=%PREFIX%\lib
set TURBOJPEG_INCLUDE_DIR=%PREFIX%\include
set CARGO_TARGET_DIR=C:\Users\Admin\Project\target-win\p12
cargo build --release --features jpeg --manifest-path spikes\p12-encoders\Cargo.toml || exit /b 1
set EXE=%CARGO_TARGET_DIR%\release\p12-encoders.exe
for /d %%d in (%CARGO_TARGET_DIR%\release\build\literaw-raw-sys-*) do if exist %%d\out\install\bin\libraw.dll set RAWBIN=%%d\out\install\bin
set PATH=%PREFIX%\bin;%RAWBIN%;%PATH%
for /f "delims=" %%d in ('dir /b /s "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\dumpbin.exe" ^| findstr Hostx64\\x64') do set DUMPBIN=%%d
for %%f in (%EXE% %RAWBIN%\libraw.dll %PREFIX%\bin\turbojpeg.dll %PREFIX%\bin\jpeg62.dll) do (
  echo == dependents %%~nxf %%~zf B
  "%DUMPBIN%" /nologo /dependents %%f | findstr /i /c:".dll"
)
dir /b %PREFIX%\bin\*.dll
%EXE% %CARGO_TARGET_DIR%\p12-out
