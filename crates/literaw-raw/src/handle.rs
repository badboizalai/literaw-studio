//! RAII `LibRawHandle` over a LibRaw `libraw_data_t` with panic-safe callbacks (SPEC-P01
//! T-P01-03, `contracts/libraw-sys-surface.md` §3). Only `open_buffer` + `unpack` + reading the
//! struct are exposed (REQ-P01-01); cancellation/time limit go through the progress callback
//! (REQ-P01-11).

use std::ffi::{c_char, c_int, c_void};
use std::io::ErrorKind;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use literaw_raw_sys as sys;
use tokio_util::sync::CancellationToken;

use crate::source::{DecodeLimits, FileKind, RawError, RawSource, sniff};

/// Extensions of the supported formats (REQ-P01-01), as normalised in `SourceInfo::ext`.
const RAW_EXTENSIONS: [&str; 9] = [
    "raf", "arw", "cr2", "cr3", "nef", "nrw", "rw2", "orf", "dng",
];

// `LibRaw_errors` (libraw_const.h): the enum is not part of the committed bindings, whose type
// allowlist is the lowercase `libraw_.*`.
const LIBRAW_SUCCESS: c_int = 0;
const LIBRAW_FILE_UNSUPPORTED: c_int = -2;
const LIBRAW_NO_THUMBNAIL: c_int = -5;
const LIBRAW_UNSUPPORTED_THUMBNAIL: c_int = -6;
const LIBRAW_INPUT_CLOSED: c_int = -7;
const LIBRAW_NOT_IMPLEMENTED: c_int = -8;
const LIBRAW_NONEXISTENT_THUMBNAIL: c_int = -9;
const LIBRAW_UNSUFFICIENT_MEMORY: c_int = -100_007;
const LIBRAW_DATA_ERROR: c_int = -100_008;
const LIBRAW_IO_ERROR: c_int = -100_009;
const LIBRAW_CANCELLED_BY_CALLBACK: c_int = -100_010;
const LIBRAW_BAD_CROP: c_int = -100_011;
const LIBRAW_TOO_BIG: c_int = -100_012;
const LIBRAW_MEMPOOL_OVERFLOW: c_int = -100_013;

/// State shared with the C callbacks; boxed so its address is stable for LibRaw.
struct CallbackCtx {
    cancel: CancellationToken,
    deadline: Option<Instant>,
    timed_out: AtomicBool,
    data_errors: AtomicU32,
}

impl CallbackCtx {
    fn should_stop(&self) -> bool {
        if self.cancel.is_cancelled() {
            return true;
        }
        let late = self.deadline.is_some_and(|d| Instant::now() >= d);
        if late {
            self.timed_out.store(true, Ordering::Relaxed);
        }
        late
    }
}

/// Owns one LibRaw handle; `Drop` always calls `libraw_close`. `'buf` is the buffer given to
/// [`Self::open_buffer`], which LibRaw reads until `recycle`/`close`. `Send` but not `Sync`.
pub struct LibRawHandle<'buf> {
    raw: NonNull<sys::libraw_data_t>,
    ctx: Box<CallbackCtx>,
    _buf: PhantomData<&'buf [u8]>,
}

// SAFETY: a LibRaw handle has no thread affinity, and every FFI call takes `&mut self`, so it is
// used by one thread at a time. It stays `!Sync` because `NonNull` is `!Sync`.
unsafe impl Send for LibRawHandle<'_> {}

impl<'buf> LibRawHandle<'buf> {
    /// `libraw_init` + `rawparams.max_raw_memory_mb` + progress/dataerror handlers.
    ///
    /// # Errors
    /// `Oom` when LibRaw cannot allocate the handle.
    pub fn new(limits: &DecodeLimits, cancel: CancellationToken) -> Result<Self, RawError> {
        // SAFETY: `libraw_init` has no preconditions and returns null on allocation failure.
        let raw = NonNull::new(unsafe { sys::libraw_init(0) }).ok_or(RawError::Oom)?;
        let handle = Self {
            raw,
            ctx: Box::new(CallbackCtx {
                cancel,
                deadline: Instant::now().checked_add(limits.max_time),
                timed_out: AtomicBool::new(false),
                data_errors: AtomicU32::new(0),
            }),
            _buf: PhantomData,
        };
        let data = std::ptr::from_ref::<CallbackCtx>(&handle.ctx)
            .cast_mut()
            .cast::<c_void>();
        // SAFETY: `raw` is a live handle from `libraw_init`; `data` points into `handle.ctx`,
        // which is heap-allocated and outlives every callback because `Drop` closes the handle
        // before the box is freed. Callbacks only take shared references to it.
        unsafe {
            (*raw.as_ptr()).rawparams.max_raw_memory_mb = limits.max_mem_mb;
            sys::libraw_set_progress_handler(raw.as_ptr(), Some(progress_cb), data);
            sys::libraw_set_dataerror_handler(raw.as_ptr(), Some(dataerror_cb), data);
        }
        Ok(handle)
    }

    /// `libraw_open_buffer`: identify the file and fill `sizes`/`idata`/`color`.
    ///
    /// # Errors
    /// `NotRaw` when LibRaw does not recognise the data, otherwise see [`Self::unpack`].
    pub fn open_buffer(&mut self, buf: &'buf [u8]) -> Result<(), RawError> {
        // SAFETY: live handle; `buf` lives for `'buf`, which outlives `self`, so LibRaw may keep
        // reading it until `recycle`/`close`.
        let rc =
            unsafe { sys::libraw_open_buffer(self.raw.as_ptr(), buf.as_ptr().cast(), buf.len()) };
        if rc == LIBRAW_FILE_UNSUPPORTED && self.data().idata.make[0] == 0 {
            return Err(RawError::NotRaw {
                detected: sniff(buf),
            });
        }
        self.check(rc)
    }

    /// [`Self::open_buffer`] on `src`; an unknown header under a RAW extension means a damaged
    /// file, not another format (AC-P01-05).
    ///
    /// # Errors
    /// `Corrupt` in that case, otherwise see [`Self::open_buffer`].
    pub(crate) fn open_source(&mut self, src: &'buf RawSource) -> Result<(), RawError> {
        self.open_buffer(src.as_bytes()).map_err(|e| match e {
            RawError::NotRaw {
                detected: FileKind::Unknown,
            } if RAW_EXTENSIONS.contains(&src.info().ext.as_str()) => RawError::Corrupt {
                reason: "unknown_header",
                partial: false,
            },
            e => e,
        })
    }

    /// `libraw_unpack`: decode the mosaic into `rawdata`.
    ///
    /// # Errors
    /// `Cancelled` (token), `Limit{time|pixels|memory}`, `Oom`, `Corrupt`, `Truncated`,
    /// `Unsupported`, `Io`, `Internal{code}`.
    pub fn unpack(&mut self) -> Result<(), RawError> {
        // SAFETY: live handle; LibRaw rejects an `unpack` before `open_*` with an error code.
        let rc = unsafe { sys::libraw_unpack(self.raw.as_ptr()) };
        self.check(rc)
    }

    /// `libraw_unpack_thumb_ex(idx)`: the bytes of JPEG preview `idx` of `thumbs_list`; `None`
    /// when LibRaw has no such preview or it is not a JPEG.
    pub(crate) fn unpack_thumb(&mut self, idx: c_int) -> Result<Option<&[u8]>, RawError> {
        // SAFETY: live handle; LibRaw bounds-checks `idx` and returns an error code.
        let rc = unsafe { sys::libraw_unpack_thumb_ex(self.raw.as_ptr(), idx) };
        if matches!(
            rc,
            LIBRAW_NO_THUMBNAIL | LIBRAW_UNSUPPORTED_THUMBNAIL | LIBRAW_NONEXISTENT_THUMBNAIL
        ) {
            return Ok(None);
        }
        self.check(rc)?;
        let thumb = &self.data().thumbnail;
        if thumb.tformat != sys::LibRaw_thumbnail_formats_LIBRAW_THUMBNAIL_JPEG
            || thumb.thumb.is_null()
        {
            return Ok(None);
        }
        // SAFETY: for a JPEG thumbnail LibRaw allocated `tlength` bytes at `thumb`; they stay
        // valid until the next `&mut self` call, which the returned borrow forbids.
        Ok(Some(unsafe {
            std::slice::from_raw_parts(thumb.thumb.cast::<u8>(), thumb.tlength as usize)
        }))
    }

    /// `libraw_recycle`: free decoded data and stop referencing the input buffer.
    pub fn recycle(&mut self) {
        // SAFETY: live handle; recycling is valid in any state.
        unsafe { sys::libraw_recycle(self.raw.as_ptr()) }
    }

    /// The LibRaw struct (`sizes`, `idata`, `color`, `rawdata`, ...).
    #[must_use]
    pub fn data(&self) -> &sys::libraw_data_t {
        // SAFETY: live handle, only mutated by LibRaw inside `&mut self` calls.
        unsafe { self.raw.as_ref() }
    }

    /// Data errors reported by LibRaw since `new` (`> 0` → partial image).
    #[must_use]
    pub fn data_errors(&self) -> u32 {
        self.ctx.data_errors.load(Ordering::Relaxed)
    }

    /// Maps a LibRaw return code (plan §2.6).
    fn check(&self, rc: c_int) -> Result<(), RawError> {
        Err(match rc {
            LIBRAW_SUCCESS => return Ok(()),
            LIBRAW_CANCELLED_BY_CALLBACK if self.ctx.timed_out.load(Ordering::Relaxed) => {
                RawError::Limit { kind: "time" }
            }
            LIBRAW_CANCELLED_BY_CALLBACK => RawError::Cancelled,
            LIBRAW_FILE_UNSUPPORTED => self.unsupported("file_unsupported"),
            LIBRAW_NOT_IMPLEMENTED => self.unsupported("not_implemented"),
            LIBRAW_INPUT_CLOSED => RawError::Io {
                kind: ErrorKind::Other,
            },
            // The datastream is an in-memory buffer: an I/O error means a read past its end.
            LIBRAW_IO_ERROR => RawError::Truncated,
            LIBRAW_UNSUFFICIENT_MEMORY => RawError::Oom,
            LIBRAW_DATA_ERROR => RawError::Corrupt {
                reason: "data_error",
                partial: false,
            },
            LIBRAW_BAD_CROP => RawError::Corrupt {
                reason: "bad_crop",
                partial: false,
            },
            LIBRAW_TOO_BIG => RawError::Limit { kind: "pixels" },
            LIBRAW_MEMPOOL_OVERFLOW => RawError::Limit { kind: "memory" },
            code => RawError::Internal { code },
        })
    }

    fn unsupported(&self, reason: &'static str) -> RawError {
        let idata = &self.data().idata;
        RawError::Unsupported {
            make: c_str(&idata.make),
            model: c_str(&idata.model),
            reason,
        }
    }
}

impl Drop for LibRawHandle<'_> {
    fn drop(&mut self) {
        // SAFETY: live handle, closed exactly once; afterwards no callback can run, so `ctx`
        // may be freed.
        unsafe { sys::libraw_close(self.raw.as_ptr()) }
    }
}

/// NUL-terminated C string from a fixed array, never reading past it (contract §3.4).
fn c_str(arr: &[c_char]) -> String {
    let bytes: Vec<u8> = arr
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c.cast_unsigned())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Returns non-zero to make LibRaw abort with `LIBRAW_CANCELLED_BY_CALLBACK`.
unsafe extern "C" fn progress_cb(
    data: *mut c_void,
    _stage: sys::LibRaw_progress,
    _iteration: c_int,
    _expected: c_int,
) -> c_int {
    // A panic must never unwind into C; treat it as a cancel.
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `data` is the `CallbackCtx` registered in `new`, alive until `libraw_close`.
        let ctx = unsafe { &*data.cast::<CallbackCtx>() };
        ctx.should_stop()
    }))
    .map_or(1, c_int::from)
}

unsafe extern "C" fn dataerror_cb(data: *mut c_void, _file: *const c_char, _offset: sys::INT64) {
    // A panic must never unwind into C; a lost count is the only consequence.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `data` is the `CallbackCtx` registered in `new`, alive until `libraw_close`.
        let ctx = unsafe { &*data.cast::<CallbackCtx>() };
        ctx.data_errors.fetch_add(1, Ordering::Relaxed);
    }));
}
