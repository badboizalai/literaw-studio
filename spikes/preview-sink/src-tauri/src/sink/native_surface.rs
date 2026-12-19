//! Mode A probe (T-F02-05, REQ-F02-08, SQ4): a `WS_CHILD` window inside the host window with a
//! wgpu DX12 swapchain on it. Probe only: answers "does it show, can DOM draw over it, does it
//! survive resize/DPI" and measures present latency. Not wired into [`super::PreviewSink`]
//! (`HWND` is not `Send`; product Mode A is IMP-GPU-020, Phase 5).
//!
//! Probe finding (TC-INT-SPKPRV-004): a transparent windowed WebView2 does not show a sibling
//! swapchain below it (airspace), so the surface sits on top and DOM overlays need region holes
//! ([`NativeSurface::punch_holes`]); no alpha blending of DOM over the surface.

use std::num::NonZeroIsize;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, RegisterClassW, SWP_NOACTIVATE,
    SWP_NOZORDER, SetWindowPos, WINDOW_EX_STYLE, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::w;

use super::SinkError;

fn io(e: impl std::fmt::Display) -> SinkError {
    SinkError::Io(e.to_string())
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: forwards the OS-supplied arguments unchanged.
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Owns the child `HWND`; declared last in [`NativeSurface`] so it is destroyed after the surface.
struct ChildWindow(HWND);

impl Drop for ChildWindow {
    fn drop(&mut self) {
        // SAFETY: we created this window and nothing else destroys it.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Child window + wgpu swapchain, created on top of its siblings (e.g. the WebView2 window).
pub struct NativeSurface {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    adapter_name: String,
    window: ChildWindow,
}

impl NativeSurface {
    /// Creates the child window at `(x, y, w, h)` (physical px, parent client coords).
    ///
    /// # Errors
    /// Returns [`SinkError`] if the window, surface, adapter or device cannot be created.
    pub fn new(parent: HWND, x: i32, y: i32, w: u32, h: u32) -> Result<Self, SinkError> {
        let class = w!("LiteRawNativeSurface");
        // SAFETY: plain Win32 calls with a valid wndproc and a static class name; a second
        // RegisterClassW fails with "class exists", which is fine.
        let hwnd = unsafe {
            let hinstance = GetModuleHandleW(None).map_err(io)?;
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&raw const wc);
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                x,
                y,
                i32::try_from(w).map_err(io)?,
                i32::try_from(h).map_err(io)?,
                Some(parent),
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(io)?
        };
        let window = ChildWindow(hwnd);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let raw = NonZeroIsize::new(hwnd.0 as isize).ok_or(SinkError::Unsupported("null hwnd"))?;
        // SAFETY: the window outlives the surface (`window` is dropped after `surface`).
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(wgpu::rwh::WindowsDisplayHandle::new().into()),
                raw_window_handle: wgpu::rwh::Win32WindowHandle::new(raw).into(),
            })
        }
        .map_err(io)?;
        let adapter =
            futures_executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
            .map_err(io)?;
        let (device, queue) =
            futures_executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(io)?;
        let config = surface
            .get_default_config(&adapter, w, h)
            .ok_or(SinkError::Unsupported("surface not supported by adapter"))?;
        surface.configure(&device, &config);
        Ok(Self {
            surface,
            device,
            queue,
            config,
            adapter_name: adapter.get_info().name,
            window,
        })
    }

    /// Child window handle.
    #[must_use]
    pub fn hwnd(&self) -> HWND {
        self.window.0
    }

    /// Name of the adapter driving the swapchain.
    #[must_use]
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Present mode chosen for the swapchain.
    #[must_use]
    pub fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    /// Cuts `holes` (child-client physical px) out of the window region so the WebView2 below
    /// shows DOM there; an empty slice restores the full window. Call again after resize.
    ///
    /// # Errors
    /// Returns [`SinkError`] if the region cannot be built or applied.
    pub fn punch_holes(&self, holes: &[RECT]) -> Result<(), SinkError> {
        let mut rc = RECT::default();
        // SAFETY: GDI region calls on our live child window; the region is owned by the window
        // after a successful SetWindowRgn, and deleted by us otherwise.
        unsafe {
            GetClientRect(self.window.0, &raw mut rc).map_err(io)?;
            let rgn = CreateRectRgn(0, 0, rc.right, rc.bottom);
            for h in holes {
                let cut = CreateRectRgn(h.left, h.top, h.right, h.bottom);
                CombineRgn(Some(rgn), Some(rgn), Some(cut), RGN_DIFF);
                let _ = DeleteObject(cut.into());
            }
            if SetWindowRgn(self.window.0, Some(rgn), true) == 0 {
                let _ = DeleteObject(rgn.into());
                return Err(SinkError::Io("SetWindowRgn failed".to_owned()));
            }
        }
        Ok(())
    }

    /// Moves/resizes the child window and reconfigures the swapchain (physical px).
    ///
    /// # Errors
    /// Returns [`SinkError`] if the window cannot be moved.
    pub fn set_bounds(&mut self, x: i32, y: i32, w: u32, h: u32) -> Result<(), SinkError> {
        // SAFETY: `hwnd` is our live child window.
        unsafe {
            SetWindowPos(
                self.window.0,
                None,
                x,
                y,
                i32::try_from(w).map_err(io)?,
                i32::try_from(h).map_err(io)?,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .map_err(io)?;
        self.config.width = w.max(1);
        self.config.height = h.max(1);
        self.surface.configure(&self.device, &self.config);
        Ok(())
    }

    /// Clears the swapchain image to `color` and presents it; returns acquire→present CPU time.
    ///
    /// # Errors
    /// Returns [`SinkError::Io`] if no swapchain image can be acquired.
    pub fn present_clear(&mut self, color: wgpu::Color) -> Result<Duration, SinkError> {
        let t0 = Instant::now();
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            other => return Err(SinkError::Io(format!("acquire: {other:?}"))),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mode-a-clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
        Ok(t0.elapsed())
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
mod live {
    // TC-INT-SPKPRV-004 (live, needs an interactive Windows desktop): raw WebView2 controller with
    // a transparent background over the Mode A child surface in one top-level window (the harness
    // has no Tauri host yet, as in T-F02-03/04). Screen capture answers: surface visible, DOM
    // overlay visible on top, resize + DPI 150% (WebView2 RasterizationScale 1.5) still aligned.
    use super::*;
    use std::sync::mpsc;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_COLOR, CreateCoreWebView2Environment, ICoreWebView2Controller,
        ICoreWebView2Controller2, ICoreWebView2Controller3,
    };
    use webview2_com::{
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, WebMessageReceivedEventHandler,
    };
    use windows::Win32::Foundation::{E_FAIL, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
        SRCCOPY, SelectObject,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, TranslateMessage, WS_CLIPCHILDREN,
        WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

    const FRAMES: u32 = 300;
    const SCALE: f64 = 1.5;
    // Overlay ("crop handle") in CSS px; at SCALE it lands at OVERLAY * 1.5 physical px.
    const OVERLAY: (f64, f64, f64, f64) = (200.0, 150.0, 100.0, 80.0);
    const SURFACE_MARGIN: i32 = 40;
    const PAGE: &str = r"<!doctype html><html><body style='margin:0;background:transparent'>
<div style='position:fixed;left:200px;top:150px;width:100px;height:80px;background:#f00'></div>
<script>chrome.webview.postMessage(JSON.stringify({t:'ready',dpr:devicePixelRatio}));
addEventListener('resize',()=>chrome.webview.postMessage(JSON.stringify({t:'resized',w:innerWidth})));
</script></body></html>";

    fn pump() {
        let mut msg = MSG::default();
        // SAFETY: standard message pump on the thread that owns the windows and WebView2.
        unsafe {
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
    }

    fn settle(ms: u64) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for(rx: &mpsc::Receiver<serde_json::Value>, t: &str) -> serde_json::Value {
        let t0 = Instant::now();
        loop {
            pump();
            if let Ok(m) = rx.try_recv()
                && m["t"] == t
            {
                return m;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(30),
                "timeout waiting for {t}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut rc = RECT::default();
        // SAFETY: live window, valid out-param.
        unsafe { GetClientRect(hwnd, &raw mut rc) }.expect("client rect");
        (rc.right - rc.left, rc.bottom - rc.top)
    }

    /// Screen pixels of the client area, BGRA top-down (what DWM actually composited).
    fn capture(hwnd: HWND) -> (i32, i32, Vec<u8>) {
        let (w, h) = client_size(hwnd);
        let mut px = vec![0_u8; (w * h * 4) as usize];
        // SAFETY: GDI objects are created, used and released within this block.
        unsafe {
            let mut pt = POINT::default();
            assert!(ClientToScreen(hwnd, &raw mut pt).as_bool());
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp.into());
            BitBlt(mem, 0, 0, w, h, Some(screen), pt.x, pt.y, SRCCOPY).expect("BitBlt");
            SelectObject(mem, old);
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let rows = GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                Some(px.as_mut_ptr().cast()),
                &raw mut bi,
                DIB_RGB_COLORS,
            );
            assert_eq!(rows, h, "GetDIBits");
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
        }
        (w, h, px)
    }

    fn rgb(cap: &(i32, i32, Vec<u8>), x: i32, y: i32) -> (u8, u8, u8) {
        let i = ((y * cap.0 + x) * 4) as usize;
        (cap.2[i + 2], cap.2[i + 1], cap.2[i])
    }

    fn is_green(c: (u8, u8, u8)) -> bool {
        c.1 > 200 && c.0 < 60 && c.2 < 60
    }

    fn is_red(c: (u8, u8, u8)) -> bool {
        c.0 > 200 && c.1 < 60 && c.2 < 60
    }

    /// 32-bit top-down BMP (no image crate in the spike).
    fn save_bmp(cap: &(i32, i32, Vec<u8>), name: &str) -> String {
        let dir = std::env::var_os("SPIKE_MODE_A_OUT")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let path = dir.join(name);
        let mut f = Vec::with_capacity(54 + cap.2.len());
        f.extend_from_slice(b"BM");
        f.extend_from_slice(&(54 + cap.2.len() as u32).to_le_bytes());
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&54_u32.to_le_bytes());
        f.extend_from_slice(&40_u32.to_le_bytes());
        f.extend_from_slice(&cap.0.to_le_bytes());
        f.extend_from_slice(&(-cap.1).to_le_bytes());
        f.extend_from_slice(&1_u16.to_le_bytes());
        f.extend_from_slice(&32_u16.to_le_bytes());
        f.extend_from_slice(&[0; 24]);
        f.extend_from_slice(&cap.2);
        std::fs::write(&path, f).expect("write bmp");
        path.display().to_string()
    }

    fn pct(v: &mut [f64], p: f64) -> f64 {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * p).round() as usize]
    }

    fn controller(parent: HWND) -> ICoreWebView2Controller {
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(|handler| {
                // SAFETY: async create on the STA thread; completion arrives via the pump.
                unsafe { CreateCoreWebView2Environment(&handler) }
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, env| {
                hr?;
                tx.send(env).map_err(|_| E_FAIL.into())
            }),
        )
        .expect("environment");
        let env = rx.recv().expect("env").expect("env present");
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                // SAFETY: `parent` is a live window owned by this thread.
                unsafe { env.CreateCoreWebView2Controller(parent, &handler) }
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, c| {
                hr?;
                tx.send(c).map_err(|_| E_FAIL.into())
            }),
        )
        .expect("controller");
        rx.recv().expect("ctl").expect("ctl present")
    }

    /// Physical rect of the native surface for a given parent client size.
    fn surface_rect(cw: i32, ch: i32) -> (i32, i32, u32, u32) {
        let m = SURFACE_MARGIN;
        (m, m, (cw - 2 * m) as u32, (ch - 2 * m) as u32)
    }

    /// Checks one screenshot: green inside the surface, red overlay at its 150% position, and
    /// green where the overlay would be at 100% (proves the DPI mapping).
    fn check(cap: &(i32, i32, Vec<u8>)) -> (bool, bool, bool) {
        let (ox, oy, ow, oh) = OVERLAY;
        let s = |v: f64| (v * SCALE).round() as i32;
        let (cw, ch) = (cap.0, cap.1);
        let (sx, sy, sw, sh) = surface_rect(cw, ch);
        let surface_pts = [
            (sx + 10, sy + 10),
            (sx + sw as i32 - 10, sy + sh as i32 - 10),
            (sx + sw as i32 / 2, sy + sh as i32 - 10),
        ];
        let surface = surface_pts.iter().all(|&(x, y)| is_green(rgb(cap, x, y)));
        let overlay = is_red(rgb(cap, s(ox + ow / 2.0), s(oy + oh / 2.0)));
        // Inside the 100% overlay box but outside the 150% one.
        let dpi = is_green(rgb(cap, (ox + 10.0) as i32, (oy + 10.0) as i32));
        (surface, overlay, dpi)
    }

    #[test]
    fn live_mode_a_probe() {
        let green = wgpu::Color {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        };
        // SAFETY: process-wide setting before any window exists; error = already set, ignored.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: test thread becomes the STA UI thread that owns the windows and WebView2.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .expect("CoInitializeEx");
        // SAFETY: predefined STATIC class, no parent; the window lives until process exit.
        let parent = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("spike-mode-a"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
                100,
                100,
                900,
                700,
                None,
                None,
                None,
                None,
            )
        }
        .expect("parent hwnd");
        // SAFETY: live top-level window; topmost so the screen capture sees it.
        unsafe {
            SetWindowPos(
                parent,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            )
        }
        .expect("topmost");
        // SAFETY: live window.
        let monitor_dpi = unsafe { GetDpiForWindow(parent) };

        let ctl = controller(parent);
        let (cw, ch) = client_size(parent);
        // SAFETY: UI-thread COM calls on a live controller.
        let webview = unsafe {
            ctl.cast::<ICoreWebView2Controller2>()
                .expect("Controller2")
                .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 0,
                    R: 0,
                    G: 0,
                    B: 0,
                })
                .expect("transparent background");
            let c3 = ctl.cast::<ICoreWebView2Controller3>().expect("Controller3");
            c3.SetShouldDetectMonitorScaleChanges(false)
                .expect("no auto scale");
            c3.SetRasterizationScale(SCALE).expect("scale 1.5");
            ctl.SetBounds(RECT {
                left: 0,
                top: 0,
                right: cw,
                bottom: ch,
            })
            .expect("bounds");
            ctl.CoreWebView2().expect("webview")
        };
        let (msg_tx, msg_rx) = mpsc::channel::<serde_json::Value>();
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut s = PWSTR::null();
                // SAFETY: out-param CoTaskMem string, freed by `take_pwstr`.
                unsafe { args.TryGetWebMessageAsString(&raw mut s) }?;
                if let Ok(v) = serde_json::from_str(&webview2_com::take_pwstr(s)) {
                    let _ = msg_tx.send(v);
                }
            }
            Ok(())
        }));
        let mut token = 0_i64;
        let page = HSTRING::from(PAGE);
        // SAFETY: UI-thread COM calls; `page` outlives the call.
        unsafe {
            webview
                .add_WebMessageReceived(&handler, &raw mut token)
                .expect("add handler");
            webview
                .NavigateToString(PCWSTR(page.as_ptr()))
                .expect("navigate");
        }
        let dpr = wait_for(&msg_rx, "ready")["dpr"].as_f64().unwrap_or(0.0);

        // Created after the WebView2 child, then pushed to the bottom of the z-order.
        let (sx, sy, sw, sh) = surface_rect(cw, ch);
        let mut native = NativeSurface::new(parent, sx, sy, sw, sh).expect("native surface");

        let shot = |native: &mut NativeSurface, name: &str| {
            for _ in 0..4 {
                native.present_clear(green).expect("present");
            }
            settle(400);
            let cap = capture(parent);
            let path = save_bmp(&cap, name);
            (cap, path)
        };

        let z = |native: &NativeSurface, after: HWND| {
            // SAFETY: live child window.
            unsafe {
                SetWindowPos(
                    native.hwnd(),
                    Some(after),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            }
            .expect("z-order");
        };
        // Overlay rect in surface-client physical px.
        let hole = |sx: i32, sy: i32| {
            let (ox, oy, ow, oh) = OVERLAY;
            let s = |v: f64| (v * SCALE).round() as i32;
            RECT {
                left: s(ox) - sx,
                top: s(oy) - sy,
                right: s(ox + ow) - sx,
                bottom: s(oy + oh) - sy,
            }
        };

        // A) surface below the transparent WebView2 (true DOM-over-surface).
        z(&native, HWND_BOTTOM);
        let (cap_a, shot_a) = shot(&mut native, "mode_a_below_webview.bmp");
        let (surface_below, overlay_below, _) = check(&cap_a);

        // B) surface above WebView2: airspace hides the DOM overlay.
        z(&native, HWND_TOP);
        let (cap_b, shot_b) = shot(&mut native, "mode_a_on_top.bmp");
        let (surface_top, overlay_top, _) = check(&cap_b);

        // C) on top with a window-region hole where the DOM overlay is.
        native.punch_holes(&[hole(sx, sy)]).expect("holes");
        let (cap_c, shot_c) = shot(&mut native, "mode_a_hole.bmp");
        let (surface_hole, overlay_hole, dpi_hole) = check(&cap_c);

        // Present latency while the surface is visible (C); alternate colors each frame.
        let mut present_ms = Vec::with_capacity(FRAMES as usize);
        let t0 = Instant::now();
        for g in 0..FRAMES {
            let v = f64::from(g % 2);
            let c = wgpu::Color {
                r: v,
                g: 0.5,
                b: 1.0 - v,
                a: 1.0,
            };
            present_ms.push(native.present_clear(c).expect("present").as_secs_f64() * 1000.0);
            pump();
        }
        let fps = f64::from(FRAMES) / t0.elapsed().as_secs_f64();

        // D) resize the host window; WebView2, surface and hole follow.
        // SAFETY: live top-level window.
        unsafe { SetWindowPos(parent, None, 0, 0, 1200, 850, SWP_NOMOVE | SWP_NOZORDER) }
            .expect("resize");
        let (cw2, ch2) = client_size(parent);
        // SAFETY: UI-thread COM call on a live controller.
        unsafe {
            ctl.SetBounds(RECT {
                left: 0,
                top: 0,
                right: cw2,
                bottom: ch2,
            })
        }
        .expect("bounds");
        let (sx2, sy2, sw2, sh2) = surface_rect(cw2, ch2);
        native.set_bounds(sx2, sy2, sw2, sh2).expect("set_bounds");
        native.punch_holes(&[hole(sx2, sy2)]).expect("holes");
        let _ = wait_for(&msg_rx, "resized");
        let (cap_d, shot_d) = shot(&mut native, "mode_a_resized.bmp");
        let (surface_d, overlay_d, dpi_d) = check(&cap_d);
        let dpr_ok = (dpr - SCALE).abs() < 1e-6;
        let resize_dpi_ok = surface_d && overlay_d && dpi_hole && dpi_d && dpr_ok;

        let report = serde_json::json!({
            "tc": "TC-INT-SPKPRV-004",
            "adapter": native.adapter_name(),
            "present_mode": format!("{:?}", native.present_mode()),
            "monitor_dpi": monitor_dpi,
            "webview_device_pixel_ratio": dpr,
            "client_before": [cw, ch], "client_after": [cw2, ch2],
            "mode_a_probe": {
                "surface_visible": surface_top,
                "dom_overlay_visible": surface_below && overlay_below,
                "resize_dpi_ok": resize_dpi_ok,
                "notes": format!(
                    "A below transparent WebView2 surface/overlay={surface_below}/{overlay_below}; \
                     B on top={surface_top}/{overlay_top}; C on top + SetWindowRgn hole={surface_hole}/{overlay_hole}; \
                     D resized={surface_d}/{overlay_d}; DPI 150% via RasterizationScale dpr={dpr} map ok={dpi_hole}/{dpi_d}"
                ),
            },
            "present_ms": {
                "n": FRAMES,
                "p50": pct(&mut present_ms, 0.5),
                "p95": pct(&mut present_ms, 0.95),
                "p99": pct(&mut present_ms, 0.99),
            },
            "present_fps": fps,
            "screenshots": [shot_a, shot_b, shot_c, shot_d],
        });
        println!("MODE_A_REPORT {report}");
        // Airspace: the DOM never draws over the swapchain; only a region hole exposes it.
        assert!(surface_top && !overlay_top, "on-top: {report}");
        assert!(surface_hole && overlay_hole, "hole: {report}");
        assert!(resize_dpi_ok, "resize/DPI: {report}");
    }
}
