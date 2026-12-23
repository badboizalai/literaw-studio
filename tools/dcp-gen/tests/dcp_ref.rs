//! SPEC-P04 T-P04-12, AC-P04-05: `DcpTables::apply` against the independent Python reference
//! `tools/dcp-ref/dcp_ref.py` on DCP-SYN.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use dcp_gen::dcp_syn_valid;
use literaw_color::dcp::{DcpLimits, DcpTables, parse_dcp};
use literaw_color::measure::{Mt0, image_stats};

const REFERENCE: &str = include_str!("../../dcp-ref/reference.csv");

// TC-GOLD-COLOR-003: MT-1 ΔE00 max ≤ 0.1
#[test]
fn tc_gold_color_003_matches_dcp_ref() {
    let tables: BTreeMap<_, _> = dcp_syn_valid()
        .into_iter()
        .filter_map(|(name, bytes)| {
            let dcp = parse_dcp(&bytes, &DcpLimits::default()).unwrap();
            Some((name, DcpTables::new(&dcp).unwrap()?))
        })
        .collect();
    let mt = Mt0::new().unwrap();
    let mut cases: BTreeMap<String, [Vec<_>; 3]> = BTreeMap::new();
    for line in REFERENCE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(',').collect();
        let n: Vec<f32> = f[1..].iter().map(|x| x.parse().unwrap()).collect();
        let t = &tables[f[0]];
        let input = [n[2], n[3], n[4]];
        let got = t.apply(input, t.hsm_blend(f64::from(n[0])), n[1] / 100.0);
        let case = cases.entry(f[..3].join(" ")).or_default();
        for (out, c) in case.iter_mut().zip([got, [n[5], n[6], n[7]], input]) {
            out.push(mt.mt1(c));
        }
    }
    assert_eq!(cases.len(), 7);
    for (name, [got, want, input]) in &cases {
        let s = image_stats(got, want, None);
        eprintln!("{name}: {s:?}");
        assert!(s.count >= 60 && s.max <= 0.1, "{name}: {s:?}");
        // The reference must differ from the input, or the comparison proves nothing.
        assert!(image_stats(input, want, None).max > 1.0, "{name}");
    }
}
