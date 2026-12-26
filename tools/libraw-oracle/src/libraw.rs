//! `libraw_dcraw_process`: AHD on Bayer, 3-pass on X-Trans (`user_qual = 3` selects both),
//! linear camera-native output.

use literaw_core::nodes::demosaic::tile::Roi;
use literaw_raw::RawImage;
use literaw_raw_sys as sys;

use crate::{OracleError, Rgb};

struct Handle(*mut sys::libraw_data_t);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: non-null handle from `libraw_init`, closed exactly once.
        unsafe { sys::libraw_close(self.0) }
    }
}

struct Image(*mut sys::libraw_processed_image_t);

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: non-null image from `libraw_dcraw_make_mem_image`, freed exactly once.
        unsafe { sys::libraw_dcraw_clear_mem(self.0) }
    }
}

fn check(step: &'static str, rc: i32) -> Result<(), OracleError> {
    if rc == 0 {
        Ok(())
    } else {
        Err(OracleError::LibRaw(step, rc))
    }
}

/// The `roi` of LibRaw's full demosaic of `bytes`, scaled to `[0, 1]`.
#[allow(clippy::many_single_char_names)] // r, g, b, w, h
pub(crate) fn demosaic(bytes: &[u8], raw: &RawImage, roi: Roi) -> Result<Vec<Rgb>, OracleError> {
    // SAFETY: `libraw_init` has no preconditions and returns null on allocation failure.
    let lr = unsafe { sys::libraw_init(0) };
    if lr.is_null() {
        return Err(OracleError::Unsupported("libraw_init failed"));
    }
    let lr = Handle(lr);
    // SAFETY: live handle; `bytes` outlives it (`lr` is dropped before this function returns).
    check("open", unsafe {
        sys::libraw_open_buffer(lr.0, bytes.as_ptr().cast(), bytes.len())
    })?;
    // SAFETY: live, opened handle.
    check("unpack", unsafe { sys::libraw_unpack(lr.0) })?;
    let [r, g, b] = raw.color.wb_as_shot;
    // SAFETY: live handle; `params` is plain data that LibRaw reads in `dcraw_process`.
    unsafe {
        let p = &mut (*lr.0).params;
        p.user_qual = 3;
        p.output_color = 0;
        p.output_bps = 16;
        p.gamm[0] = 1.0;
        p.gamm[1] = 1.0;
        p.no_auto_bright = 1;
        p.adjust_maximum_thr = 0.0;
        p.highlight = 1;
        p.user_mul = [r, g, b, g];
        p.user_flip = 0;
        p.use_fuji_rotate = 0;
    }
    // SAFETY: live, unpacked handle.
    check("dcraw_process", unsafe { sys::libraw_dcraw_process(lr.0) })?;

    let mut err = 0;
    // SAFETY: live, processed handle; `err` is a valid out-pointer.
    let img = unsafe { sys::libraw_dcraw_make_mem_image(lr.0, &raw mut err) };
    if img.is_null() {
        return Err(OracleError::LibRaw("make_mem_image", err));
    }
    let img = Image(img);
    // SAFETY: non-null image, alive as long as `img`.
    let head = unsafe { &*img.0 };
    let (w, h) = (usize::from(head.width), usize::from(head.height));
    if head.colors != 3 || head.bits != 16 {
        return Err(OracleError::Unsupported("LibRaw output is not 16-bit RGB"));
    }
    if (w, h) != (raw.width as usize, raw.height as usize) {
        return Err(OracleError::Unsupported("LibRaw output size differs"));
    }
    if head.data_size as usize != w * h * 6 {
        return Err(OracleError::Unsupported("LibRaw output is truncated"));
    }
    // SAFETY: `data` is a flexible array of `data_size` bytes following the header.
    let data =
        unsafe { std::slice::from_raw_parts((&raw const (*img.0).data).cast::<u8>(), w * h * 6) };
    let mut out = Vec::with_capacity(roi.w as usize * roi.h as usize);
    for y in roi.y..roi.y + roi.h {
        for x in roi.x..roi.x + roi.w {
            let at = (y as usize * w + x as usize) * 6;
            out.push(std::array::from_fn(|c| {
                let v = u16::from_ne_bytes([data[at + 2 * c], data[at + 2 * c + 1]]);
                f32::from(v) / f32::from(u16::MAX)
            }));
        }
    }
    Ok(out)
}
