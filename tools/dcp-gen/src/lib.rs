//! Synthetic DNG Camera Profile (DCP-SYN) generator (SPEC-P04 AC-P04-05, T-P04-11).
//!
//! Produces deterministic valid DCP binaries (never third-party) and the 5 malformed
//! fixtures required by `contracts/golden-manifest.json`.
#![forbid(unsafe_code)]
#![allow(
    clippy::must_use_candidate,
    clippy::missing_panics_doc,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

const TAG_UNIQUE_CAMERA_MODEL: u16 = 50708;
const TAG_COLOR_MATRIX_1: u16 = 50721;
const TAG_COLOR_MATRIX_2: u16 = 50722;
const TAG_CALIBRATION_ILLUMINANT_1: u16 = 50778;
const TAG_CALIBRATION_ILLUMINANT_2: u16 = 50779;
const TAG_PROFILE_NAME: u16 = 50936;
const TAG_PROFILE_HUE_SAT_MAP_DIMS: u16 = 50937;
const TAG_PROFILE_HUE_SAT_MAP_DATA_1: u16 = 50938;
const TAG_PROFILE_HUE_SAT_MAP_DATA_2: u16 = 50939;
const TAG_PROFILE_TONE_CURVE: u16 = 50940;
const TAG_PROFILE_EMBED_POLICY: u16 = 50941;
const TAG_PROFILE_COPYRIGHT: u16 = 50942;
const TAG_FORWARD_MATRIX_1: u16 = 50964;
const TAG_FORWARD_MATRIX_2: u16 = 50965;
const TAG_PROFILE_LOOK_TABLE_DIMS: u16 = 50981;
const TAG_PROFILE_LOOK_TABLE_DATA: u16 = 50982;
const TAG_PROFILE_HUE_SAT_MAP_ENCODING: u16 = 51107;
const TAG_PROFILE_LOOK_TABLE_ENCODING: u16 = 51108;
const TAG_BASELINE_EXPOSURE_OFFSET: u16 = 51109;

const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_SRATIONAL: u16 = 10;
const TYPE_FLOAT: u16 = 11;

const RATIONAL_DEN: i32 = 10_000;

/// Byte order of the encoded DCP container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    /// Little-endian (`IIRC`).
    Little,
    /// Big-endian (`MMCR`).
    Big,
}

impl Endian {
    fn put_u16(self, dst: &mut Vec<u8>, v: u16) {
        match self {
            Self::Little => dst.extend_from_slice(&v.to_le_bytes()),
            Self::Big => dst.extend_from_slice(&v.to_be_bytes()),
        }
    }

    fn put_u32(self, dst: &mut Vec<u8>, v: u32) {
        match self {
            Self::Little => dst.extend_from_slice(&v.to_le_bytes()),
            Self::Big => dst.extend_from_slice(&v.to_be_bytes()),
        }
    }

    fn put_i32(self, dst: &mut Vec<u8>, v: i32) {
        match self {
            Self::Little => dst.extend_from_slice(&v.to_le_bytes()),
            Self::Big => dst.extend_from_slice(&v.to_be_bytes()),
        }
    }

    fn put_f32(self, dst: &mut Vec<u8>, v: f32) {
        match self {
            Self::Little => dst.extend_from_slice(&v.to_le_bytes()),
            Self::Big => dst.extend_from_slice(&v.to_be_bytes()),
        }
    }
}

/// 3D HSV table payload for [`DcpSpec`].
#[derive(Debug, Clone)]
pub struct TableSpec {
    /// `(hue_divs, sat_divs, val_divs)`.
    pub dims: [u32; 3],
    /// Encoding: `0` = linear, `1` = sRGB gamma on V.
    pub encoding: u32,
    /// Flattened `(ΔH°, Sscale, Vscale)` entries.
    pub data1: Vec<[f32; 3]>,
    /// Optional second-illuminant entries (HSM only).
    pub data2: Option<Vec<[f32; 3]>>,
}

/// Description of a synthetic DCP profile to encode.
#[derive(Debug, Clone)]
pub struct DcpSpec {
    /// Container byte order.
    pub endian: Endian,
    /// `UniqueCameraModel` (50708).
    pub camera_model: String,
    /// `ProfileName` (50936).
    pub profile_name: String,
    /// `ProfileCopyright` (50942).
    pub copyright: Option<String>,
    /// `ColorMatrix1` (50721).
    pub cm1: [[f64; 3]; 3],
    /// `ColorMatrix2` (50722).
    pub cm2: Option<[[f64; 3]; 3]>,
    /// `ForwardMatrix1` (50964).
    pub fm1: Option<[[f64; 3]; 3]>,
    /// `ForwardMatrix2` (50965).
    pub fm2: Option<[[f64; 3]; 3]>,
    /// `CalibrationIlluminant1` (50778), EXIF `LightSource`.
    pub illum1: Option<u16>,
    /// `CalibrationIlluminant2` (50779), EXIF `LightSource`.
    pub illum2: Option<u16>,
    /// `ProfileHueSatMap*`.
    pub hsm: Option<TableSpec>,
    /// `ProfileLookTable*`.
    pub look: Option<TableSpec>,
    /// `ProfileEmbedPolicy` (50941).
    pub embed_policy: u32,
    /// `BaselineExposureOffset` (51109) in EV.
    pub baseline_exposure_offset: f64,
    /// Emit a dummy `ProfileToneCurve` (50940) to test that it is ignored.
    pub include_tone_curve: bool,
}

fn encode_ascii(s: &str) -> (u32, Vec<u8>) {
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    (b.len() as u32, b)
}

fn encode_mat(e: Endian, m: &[[f64; 3]; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 * 8);
    for row in m {
        for &v in row {
            let num = (v * f64::from(RATIONAL_DEN)).round() as i32;
            e.put_i32(&mut out, num);
            e.put_i32(&mut out, RATIONAL_DEN);
        }
    }
    out
}

fn encode_floats(e: Endian, triples: &[[f32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(triples.len() * 12);
    for &[h, s, v] in triples {
        e.put_f32(&mut out, h);
        e.put_f32(&mut out, s);
        e.put_f32(&mut out, v);
    }
    out
}

fn encode_u16(e: Endian, v: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(2);
    e.put_u16(&mut out, v);
    out
}

fn encode_u32(e: Endian, v: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(4);
    e.put_u32(&mut out, v);
    out
}

fn encode_u32_slice(e: Endian, vals: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        e.put_u32(&mut out, v);
    }
    out
}

/// Encode a raw IFD0 with explicit tags `(tag, type, count, raw_bytes)` and `next_ifd_offset`.
pub fn encode_raw_ifd(
    endian: Endian,
    mut tags: Vec<(u16, u16, u32, Vec<u8>)>,
    next_ifd_offset: u32,
) -> Vec<u8> {
    tags.sort_by_key(|t| t.0);
    let count = tags.len() as u16;
    let ifd_size = 2 + usize::from(count) * 12 + 4;
    let mut buf = Vec::new();
    match endian {
        Endian::Little => buf.extend_from_slice(b"IIRC"),
        Endian::Big => buf.extend_from_slice(b"MMCR"),
    }
    endian.put_u32(&mut buf, 8);
    endian.put_u16(&mut buf, count);

    let mut data_offset = 8 + ifd_size;
    let mut payload = Vec::new();
    for (tag, ty, cnt, raw) in tags {
        endian.put_u16(&mut buf, tag);
        endian.put_u16(&mut buf, ty);
        endian.put_u32(&mut buf, cnt);
        if raw.len() <= 4 {
            let mut inline = [0u8; 4];
            inline[..raw.len()].copy_from_slice(&raw);
            buf.extend_from_slice(&inline);
        } else {
            endian.put_u32(&mut buf, data_offset as u32);
            data_offset += raw.len();
            payload.extend_from_slice(&raw);
            // Word-align subsequent values per TIFF 6.0 convention.
            if !data_offset.is_multiple_of(2) {
                payload.push(0);
                data_offset += 1;
            }
        }
    }
    endian.put_u32(&mut buf, next_ifd_offset);
    buf.extend_from_slice(&payload);
    buf
}

fn push_table(
    tags: &mut Vec<(u16, u16, u32, Vec<u8>)>,
    e: Endian,
    tbl: &TableSpec,
    dims_tag: u16,
    data1_tag: u16,
    data2_tag: Option<u16>,
    enc_tag: u16,
) {
    tags.push((dims_tag, TYPE_LONG, 3, encode_u32_slice(e, &tbl.dims)));
    tags.push((
        data1_tag,
        TYPE_FLOAT,
        (tbl.data1.len() * 3) as u32,
        encode_floats(e, &tbl.data1),
    ));
    if let (Some(tag2), Some(d2)) = (data2_tag, &tbl.data2) {
        tags.push((
            tag2,
            TYPE_FLOAT,
            (d2.len() * 3) as u32,
            encode_floats(e, d2),
        ));
    }
    tags.push((enc_tag, TYPE_LONG, 1, encode_u32(e, tbl.encoding)));
}

/// Encode a [`DcpSpec`] into a valid DCP byte buffer.
pub fn encode_dcp(spec: &DcpSpec) -> Vec<u8> {
    let e = spec.endian;
    let mut tags: Vec<(u16, u16, u32, Vec<u8>)> = Vec::new();

    if !spec.camera_model.is_empty() {
        let (cnt, raw) = encode_ascii(&spec.camera_model);
        tags.push((TAG_UNIQUE_CAMERA_MODEL, TYPE_ASCII, cnt, raw));
    }
    tags.push((
        TAG_COLOR_MATRIX_1,
        TYPE_SRATIONAL,
        9,
        encode_mat(e, &spec.cm1),
    ));
    if let Some(cm2) = &spec.cm2 {
        tags.push((TAG_COLOR_MATRIX_2, TYPE_SRATIONAL, 9, encode_mat(e, cm2)));
    }
    if let Some(i1) = spec.illum1 {
        tags.push((
            TAG_CALIBRATION_ILLUMINANT_1,
            TYPE_SHORT,
            1,
            encode_u16(e, i1),
        ));
    }
    if let Some(i2) = spec.illum2 {
        tags.push((
            TAG_CALIBRATION_ILLUMINANT_2,
            TYPE_SHORT,
            1,
            encode_u16(e, i2),
        ));
    }
    if !spec.profile_name.is_empty() {
        let (cnt, raw) = encode_ascii(&spec.profile_name);
        tags.push((TAG_PROFILE_NAME, TYPE_ASCII, cnt, raw));
    }
    if let Some(hsm) = &spec.hsm {
        push_table(
            &mut tags,
            e,
            hsm,
            TAG_PROFILE_HUE_SAT_MAP_DIMS,
            TAG_PROFILE_HUE_SAT_MAP_DATA_1,
            Some(TAG_PROFILE_HUE_SAT_MAP_DATA_2),
            TAG_PROFILE_HUE_SAT_MAP_ENCODING,
        );
    }
    if spec.include_tone_curve {
        let mut curve = Vec::with_capacity(16);
        for v in [0.0f32, 0.0, 1.0, 1.0] {
            e.put_f32(&mut curve, v);
        }
        tags.push((TAG_PROFILE_TONE_CURVE, TYPE_FLOAT, 4, curve));
    }
    tags.push((
        TAG_PROFILE_EMBED_POLICY,
        TYPE_LONG,
        1,
        encode_u32(e, spec.embed_policy),
    ));
    if let Some(cp) = &spec.copyright {
        let (cnt, raw) = encode_ascii(cp);
        tags.push((TAG_PROFILE_COPYRIGHT, TYPE_ASCII, cnt, raw));
    }
    if let Some(fm1) = &spec.fm1 {
        tags.push((TAG_FORWARD_MATRIX_1, TYPE_SRATIONAL, 9, encode_mat(e, fm1)));
    }
    if let Some(fm2) = &spec.fm2 {
        tags.push((TAG_FORWARD_MATRIX_2, TYPE_SRATIONAL, 9, encode_mat(e, fm2)));
    }
    if let Some(look) = &spec.look {
        push_table(
            &mut tags,
            e,
            look,
            TAG_PROFILE_LOOK_TABLE_DIMS,
            TAG_PROFILE_LOOK_TABLE_DATA,
            None,
            TAG_PROFILE_LOOK_TABLE_ENCODING,
        );
    }
    if spec.baseline_exposure_offset != 0.0 {
        let mut rat = Vec::with_capacity(8);
        e.put_i32(
            &mut rat,
            (spec.baseline_exposure_offset * f64::from(RATIONAL_DEN)).round() as i32,
        );
        e.put_i32(&mut rat, RATIONAL_DEN);
        tags.push((TAG_BASELINE_EXPOSURE_OFFSET, TYPE_SRATIONAL, 1, rat));
    }

    encode_raw_ifd(e, tags, 0)
}

/// Deterministic synthetic smooth HSM/Look table of shape `(h, s, v)`.
pub fn synth_table(dims: [u32; 3], phase: f32) -> Vec<[f32; 3]> {
    let [h, s, v] = dims;
    let mut out = Vec::with_capacity((h * s * v) as usize);
    for vi in 0..v {
        let vf = if v > 1 {
            vi as f32 / (v - 1) as f32
        } else {
            0.5
        };
        for hi in 0..h {
            let hf = hi as f32 / h as f32;
            let angle = hf * std::f32::consts::TAU + phase;
            for si in 0..s {
                let sf = if s > 1 {
                    si as f32 / (s - 1) as f32
                } else {
                    0.5
                };
                let dh = 6.0 * angle.sin() * sf;
                let ds = 1.0 + 0.15 * angle.cos() * sf;
                let dv = 1.0 + 0.08 * (vf - 0.5) * angle.sin();
                out.push([dh, ds, dv]);
            }
        }
    }
    out
}

/// Synthetic invertible diagonally-dominant `ColorMatrix1` (StdA).
pub const SYNTH_CM1: [[f64; 3]; 3] = [
    [0.9500, -0.1000, 0.0200],
    [-0.0800, 1.0200, -0.0400],
    [0.0100, -0.0900, 0.9600],
];

/// Synthetic invertible `ColorMatrix2` (D65).
pub const SYNTH_CM2: [[f64; 3]; 3] = [
    [0.9000, -0.0500, -0.0200],
    [-0.0600, 1.0000, -0.0300],
    [0.0200, -0.0600, 1.0100],
];

/// Synthetic `ForwardMatrix1` (Y-row sums to 1.0).
pub const SYNTH_FM1: [[f64; 3]; 3] = [
    [0.4500, 0.3500, 0.1642],
    [0.2500, 0.6500, 0.1000],
    [0.0200, 0.1049, 0.7000],
];

/// Synthetic `ForwardMatrix2` (Y-row sums to 1.0).
pub const SYNTH_FM2: [[f64; 3]; 3] = [
    [0.4200, 0.3800, 0.1642],
    [0.2200, 0.6800, 0.1000],
    [0.0149, 0.1100, 0.7000],
];

fn base_dual_spec(endian: Endian) -> DcpSpec {
    DcpSpec {
        endian,
        camera_model: "LiteRAW Virtual Cam".to_owned(),
        profile_name: "SYN Dual FM".to_owned(),
        copyright: Some("LiteRAW Synthetic Fixture".to_owned()),
        cm1: SYNTH_CM1,
        cm2: Some(SYNTH_CM2),
        fm1: Some(SYNTH_FM1),
        fm2: Some(SYNTH_FM2),
        illum1: Some(17), // StdA (2856 K)
        illum2: Some(21), // D65 (6504 K)
        hsm: None,
        look: None,
        embed_policy: 2, // embed never
        baseline_exposure_offset: 0.25,
        include_tone_curve: true,
    }
}

/// Generate all valid `DCP-SYN` fixtures named by filename (no third-party data).
pub fn dcp_syn_valid() -> Vec<(&'static str, Vec<u8>)> {
    let single = DcpSpec {
        endian: Endian::Little,
        camera_model: "LiteRAW Virtual Cam".to_owned(),
        profile_name: "SYN Single".to_owned(),
        copyright: None,
        cm1: SYNTH_CM2,
        cm2: None,
        fm1: None,
        fm2: None,
        illum1: Some(21),
        illum2: None,
        hsm: None,
        look: None,
        embed_policy: 0,
        baseline_exposure_offset: 0.0,
        include_tone_curve: false,
    };

    let dual_little = base_dual_spec(Endian::Little);
    let dual_big = base_dual_spec(Endian::Big);

    let mut hsm_90 = base_dual_spec(Endian::Little);
    "SYN HSM 90x30x1 Linear".clone_into(&mut hsm_90.profile_name);
    hsm_90.hsm = Some(TableSpec {
        dims: [90, 30, 1],
        encoding: 0,
        data1: synth_table([90, 30, 1], 0.0),
        data2: Some(synth_table([90, 30, 1], 0.7)),
    });

    let mut hsm_36 = single.clone();
    "SYN HSM 36x8x16 sRGB".clone_into(&mut hsm_36.profile_name);
    hsm_36.hsm = Some(TableSpec {
        dims: [36, 8, 16],
        encoding: 1,
        data1: synth_table([36, 8, 16], 0.3),
        data2: None,
    });

    let mut look_36 = base_dual_spec(Endian::Little);
    "SYN Look 36x8x16 sRGB".clone_into(&mut look_36.profile_name);
    look_36.hsm = Some(TableSpec {
        dims: [6, 4, 2],
        encoding: 0,
        data1: synth_table([6, 4, 2], 0.1),
        data2: None,
    });
    look_36.look = Some(TableSpec {
        dims: [36, 8, 16],
        encoding: 1,
        data1: synth_table([36, 8, 16], 1.2),
        data2: None,
    });

    vec![
        ("1illum_no_fm.dcp", encode_dcp(&single)),
        ("2illum_fm.dcp", encode_dcp(&dual_little)),
        ("2illum_fm_be.dcp", encode_dcp(&dual_big)),
        ("hsm_90x30x1_linear.dcp", encode_dcp(&hsm_90)),
        ("hsm_36x8x16_srgb.dcp", encode_dcp(&hsm_36)),
        ("look_36x8x16_srgb.dcp", encode_dcp(&look_36)),
    ]
}

/// Generate the 5 malformed `DCP-SYN` fixtures (`contracts/golden-manifest.json`):
/// truncated, dims too large, missing CM1, cyclic IFD, wrong magic.
pub fn dcp_syn_malformed() -> Vec<(&'static str, Vec<u8>)> {
    let valid = encode_dcp(&base_dual_spec(Endian::Little));

    // 1. Truncated mid-file
    let truncated = valid[..valid.len() / 2].to_vec();

    // 2. Dimensions exceed 90x30x30
    let dims_too_large = encode_raw_ifd(
        Endian::Little,
        vec![
            (
                TAG_COLOR_MATRIX_1,
                TYPE_SRATIONAL,
                9,
                encode_mat(Endian::Little, &SYNTH_CM1),
            ),
            (
                TAG_PROFILE_HUE_SAT_MAP_DIMS,
                TYPE_LONG,
                3,
                encode_u32_slice(Endian::Little, &[91, 30, 30]),
            ),
        ],
        0,
    );

    // 3. Missing ColorMatrix1
    let (cnt_m, raw_m) = encode_ascii("LiteRAW Virtual Cam");
    let (cnt_n, raw_n) = encode_ascii("Missing CM1");
    let missing_cm1 = encode_raw_ifd(
        Endian::Little,
        vec![
            (TAG_UNIQUE_CAMERA_MODEL, TYPE_ASCII, cnt_m, raw_m),
            (TAG_PROFILE_NAME, TYPE_ASCII, cnt_n, raw_n),
        ],
        0,
    );

    // 4. Cyclic IFD (next_ifd_offset points back to IFD0 at offset 8)
    let ifd_cycle = encode_raw_ifd(
        Endian::Little,
        vec![(
            TAG_COLOR_MATRIX_1,
            TYPE_SRATIONAL,
            9,
            encode_mat(Endian::Little, &SYNTH_CM1),
        )],
        8,
    );

    // 5. Wrong magic (standard TIFF II 42 instead of IIRC)
    let mut bad_magic = valid;
    bad_magic[0..4].copy_from_slice(b"II\x2a\x00");

    vec![
        ("bad_truncated.dcp", truncated),
        ("bad_dims_too_large.dcp", dims_too_large),
        ("bad_missing_cm1.dcp", missing_cm1),
        ("bad_ifd_cycle.dcp", ifd_cycle),
        ("bad_magic.dcp", bad_magic),
    ]
}
