//! Preview target and monitor ICC path (SPEC-P04 T-P04-16, REQ-P04-14, AC-P04-08).

#![allow(clippy::expect_used)]

use literaw_app::display::target::{DisplayCaps, DisplayOutput, PreviewTarget};
use literaw_color::icc::TargetKind;
use literaw_color::icc::{IccTransformCache, icc_bytes_for};
use literaw_core::graph::{
    AdapterClass, CacheKey, NodeId, Quality, RenderCtx, Roi, cache_key, default_registry,
};
use literaw_core::nodes::output::OutputTransform;

fn caps(native_surface: bool, p3_canvas: bool, wide_gamut: bool) -> DisplayCaps {
    DisplayCaps {
        native_surface,
        p3_canvas,
        wide_gamut,
    }
}

fn icc(kind: TargetKind) -> Vec<u8> {
    icc_bytes_for(kind).expect("icc")
}

fn n18_key(out: &DisplayOutput) -> CacheKey {
    let node = default_registry().get(NodeId("N18")).expect("N18");
    let ctx = RenderCtx {
        source_fast_hash: "b3:aa".into(),
        decoder_version: "d".into(),
        working_space: "rec2020_linear",
        display_profile: out.target.icc_hash,
        adapter: AdapterClass::Gpu,
    };
    let roi = Roi {
        x: 0,
        y: 0,
        w: 1,
        h: 1,
    };
    let ext = out.target.key_ext();
    cache_key(node, &[0; 32], &[], &ext, roi, 0, Quality::Settled, &ctx)
}

// AC-P04-08
#[test]
fn target_follows_sink_caps() {
    use PreviewTarget::{DisplayIcc, DisplayP3, Srgb};
    for (c, want) in [
        (caps(false, false, false), Srgb),
        (caps(false, true, false), Srgb),
        (caps(false, false, true), Srgb),
        (caps(false, true, true), DisplayP3),
        (caps(true, false, false), DisplayIcc),
        (caps(true, true, true), DisplayIcc),
    ] {
        assert_eq!(PreviewTarget::from_sink(c), want, "{c:?}");
    }
}

// AC-P04-08: canvas targets never apply the monitor profile.
#[test]
fn webview_targets_ignore_monitor_icc() {
    let cache = IccTransformCache::default();
    let monitor = icc(TargetKind::AdobeRgbCompatible);
    for (preview, kind) in [
        (PreviewTarget::Srgb, TargetKind::Srgb),
        (PreviewTarget::DisplayP3, TargetKind::DisplayP3),
    ] {
        let out = DisplayOutput::resolve(preview, Some(&monitor), &cache);
        assert_eq!(out.target.kind, kind);
        assert_eq!(out.target.icc_hash, None);
        assert!(out.lut.is_none());
        assert!(OutputTransform::new(out.target, out.lut).is_ok());
    }
}

// REQ-P04-14: moving to another monitor changes `display_profile`, hence the N18 key.
#[test]
fn monitor_change_changes_profile_and_n18_key() {
    let cache = IccTransformCache::default();
    let resolve =
        |kind| DisplayOutput::resolve(PreviewTarget::DisplayIcc, Some(&icc(kind)), &cache);
    let a = resolve(TargetKind::DisplayP3);
    let b = resolve(TargetKind::AdobeRgbCompatible);
    assert_eq!(a.target.kind, TargetKind::IccLut);
    assert!(a.target.icc_hash.is_some() && b.target.icc_hash.is_some());
    assert_ne!(a.target.icc_hash, b.target.icc_hash);
    assert_ne!(n18_key(&a), n18_key(&b));
    assert_eq!(n18_key(&a), n18_key(&resolve(TargetKind::DisplayP3)));
    assert!(OutputTransform::new(a.target, a.lut).is_ok());
}

// REQ-P04-14: no or unreadable monitor profile falls back to sRGB instead of failing the preview.
#[test]
fn missing_or_bad_monitor_icc_falls_back_to_srgb() {
    let cache = IccTransformCache::default();
    for monitor in [None, Some(&b"not a profile"[..])] {
        let out = DisplayOutput::resolve(PreviewTarget::DisplayIcc, monitor, &cache);
        assert_eq!(out.target.kind, TargetKind::Srgb);
        assert_eq!(out.target.icc_hash, None);
        assert!(out.lut.is_none());
    }
}
