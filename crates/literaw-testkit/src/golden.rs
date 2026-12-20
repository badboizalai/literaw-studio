//! Golden harness over CPU reference output (SPEC-P02 T-P02-12, REQ-P02-18).
//!
//! Two checks: a bit-exact [`fingerprint`] for determinism (same input → same bits), and a
//! ΔE2000 tolerance [`check_delta_e`] for goldens that may drift slightly across platforms.

use literaw_color::measure::delta_e_2000;
use thiserror::Error;

/// FNV-1a offset basis and prime (64-bit).
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Debug, Error, PartialEq)]
pub enum GoldenError {
    #[error("golden size mismatch: {actual} px vs {expected} px")]
    Size { actual: usize, expected: usize },
    #[error("fingerprint mismatch: {actual:#018x} vs {expected:#018x}")]
    Fingerprint { actual: u64, expected: u64 },
    #[error("max ΔE2000 {max_de:.4} exceeds tolerance {tolerance:.4}")]
    DeltaE { max_de: f64, tolerance: f64 },
}

/// FNV-1a 64 over the little-endian bit patterns of `pixels`. Fully specified, so a stored value
/// stays valid across platforms and toolchains; any single-bit change alters it.
#[must_use]
pub fn fingerprint(pixels: &[f32]) -> u64 {
    pixels
        .iter()
        .flat_map(|v| v.to_bits().to_le_bytes())
        .fold(FNV_OFFSET, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
        })
}

/// Bit-exact check of `pixels` against a stored fingerprint.
///
/// # Errors
/// [`GoldenError::Fingerprint`] when the bits differ.
pub fn check_fingerprint(pixels: &[f32], expected: u64) -> Result<(), GoldenError> {
    let actual = fingerprint(pixels);
    if actual == expected {
        Ok(())
    } else {
        Err(GoldenError::Fingerprint { actual, expected })
    }
}

/// Largest ΔE2000 between two Lab buffers (`[L, a, b]` per pixel), accepted when ≤ `tolerance`.
/// Returns the measured maximum.
///
/// # Errors
/// [`GoldenError::Size`] if the lengths differ, [`GoldenError::DeltaE`] if the maximum exceeds
/// `tolerance`.
pub fn check_delta_e(
    actual: &[[f32; 3]],
    expected: &[[f32; 3]],
    tolerance: f64,
) -> Result<f64, GoldenError> {
    if actual.len() != expected.len() {
        return Err(GoldenError::Size {
            actual: actual.len(),
            expected: expected.len(),
        });
    }
    let max_de = actual
        .iter()
        .zip(expected)
        .map(|(a, e)| delta_e_2000(lab(*a), lab(*e)))
        .fold(0.0, f64::max);
    if max_de <= tolerance {
        Ok(max_de)
    } else {
        Err(GoldenError::DeltaE { max_de, tolerance })
    }
}

fn lab([l, a, b]: [f32; 3]) -> [f64; 3] {
    [f64::from(l), f64::from(a), f64::from(b)]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::collections::HashMap;

    use literaw_core::graph::{
        AdapterClass, CacheBudget, CachePayload, CpuExecutor, ExecRequest, MemoryNodeCache,
        NodeExec, PipelineGraph, Purpose, Quality, RenderCtx, Roi, default_registry,
        mock_executors,
    };
    use literaw_core::params::{DevelopParams, SourceKind};
    use tokio_util::sync::CancellationToken;

    use super::*;

    const W: u32 = 64;
    const H: u32 = 64;

    /// Renders the mock pixel chain over a 64² ROI and returns the output buffer.
    fn render_mock() -> Vec<f32> {
        let registry = default_registry();
        let graph =
            PipelineGraph::build(registry, SourceKind::Raw, Purpose::Preview).expect("graph");
        let nodes: HashMap<_, Box<dyn NodeExec>> = mock_executors(&graph);
        let cache = MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        });
        let ctx = RenderCtx {
            source_fast_hash: "b3:aa".into(),
            decoder_version: "libraw-0.21@x".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        };
        let cancel = CancellationToken::new();
        let out = CpuExecutor::new(registry, &graph, &nodes, &cache)
            .run(&ExecRequest {
                params: &DevelopParams::defaults_for(SourceKind::Raw),
                ctx: &ctx,
                session: "golden",
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: W,
                    h: H,
                },
                level: 2,
                quality: Quality::Settled,
                cancel: &cancel,
            })
            .expect("render");
        let CachePayload::Cpu(data) = &out.payload else {
            panic!("CPU payload")
        };
        data.to_vec()
    }

    /// Mock output as Lab with L = value, a = b = 0 (the mock is one channel).
    fn as_lab(px: &[f32]) -> Vec<[f32; 3]> {
        px.iter().map(|v| [*v, 0.0, 0.0]).collect()
    }

    #[test]
    fn mock_render_is_bit_exact_across_runs() {
        let first = render_mock();
        let second = render_mock();
        assert_eq!(first.len(), (W * H) as usize);
        let fp = fingerprint(&first);
        assert!(check_fingerprint(&second, fp).is_ok());
    }

    #[test]
    fn fingerprint_detects_one_ulp_change() {
        let mut px = render_mock();
        let fp = fingerprint(&px);
        px[1234] = f32::from_bits(px[1234].to_bits() + 1);
        assert!(matches!(
            check_fingerprint(&px, fp),
            Err(GoldenError::Fingerprint { .. })
        ));
    }

    #[test]
    fn delta_e_accepts_small_drift_and_rejects_large() {
        let golden = as_lab(&render_mock());
        let mut small = golden.clone();
        small[0][0] += 0.01;
        assert!(check_delta_e(&small, &golden, 0.5).is_ok());

        let mut large = golden.clone();
        large[7][0] += 10.0;
        assert!(matches!(
            check_delta_e(&large, &golden, 0.5),
            Err(GoldenError::DeltaE { .. })
        ));
    }

    #[test]
    fn delta_e_rejects_size_mismatch() {
        let a = vec![[50.0_f32, 0.0, 0.0]; 3];
        let b = vec![[50.0_f32, 0.0, 0.0]; 4];
        assert_eq!(
            check_delta_e(&a, &b, 1.0),
            Err(GoldenError::Size {
                actual: 3,
                expected: 4
            })
        );
    }
}
