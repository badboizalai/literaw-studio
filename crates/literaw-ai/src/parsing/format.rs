//! LRMK v1 payload (SPEC-M04, mask-format.md §4). AiResultCache handles compression.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use crate::face::{Affine2, FaceId};

use super::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError};

const MAGIC: &[u8; 4] = b"LRMK";
const VERSION: u16 = 1;
const MAX_DIMENSION: u32 = 8192;
const MAX_FACES: u16 = 32;
const MAX_PLANES: u16 = 512;
const GLOBAL: u16 = u16::MAX;
const FACE_OWNER: u8 = u8::MAX;
const PLANE_RECORD_LEN: usize = 48;

impl MaskSet {
    /// Encode the LRMK v1 payload. Returns an empty buffer if the set cannot be represented.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        encode(self).unwrap_or_default()
    }

    /// Decode LRMK v1, validating every plane's metadata and byte range before copying pixels.
    ///
    /// # Errors
    /// Returns [`ParseError::BadCache`] for malformed or unsupported payloads.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        decode(bytes).ok_or_else(|| ParseError::BadCache("invalid LRMK v1 payload".into()))
    }
}

fn area(w: u32, h: u32) -> Option<usize> {
    if w == 0 || h == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION {
        return None;
    }
    usize::try_from(w * h).ok()
}

fn stored_class(class: MaskClass) -> bool {
    // Protect is rasterized with expanded landmark contours. The ordinary eye, brow and lip
    // planes cannot reproduce those pixels on a cache hit.
    !class.is_derived() || class == MaskClass::Protect
}

fn model_label(label: &str) -> bool {
    !label.contains(';')
        && label
            .split_once('@')
            .is_some_and(|(id, version)| !id.is_empty() && !version.is_empty())
}

fn encode(set: &MaskSet) -> Option<Vec<u8>> {
    area(set.mask_w, set.mask_h)?;
    let n_faces = u16::try_from(set.faces.len()).ok()?;
    if n_faces > MAX_FACES || !set.models.iter().all(|model| model_label(model)) {
        return None;
    }
    let models = set.models.join(";");
    let models_len = u16::try_from(models.len()).ok()?;
    let planes = || {
        set.global
            .iter()
            .map(|(&class, plane)| (class, GLOBAL, plane))
            .chain((0..n_faces).zip(&set.faces).flat_map(|(face_idx, face)| {
                face.planes
                    .iter()
                    .map(move |(&class, plane)| (class, face_idx, plane))
            }))
            .filter(|(class, _, _)| stored_class(*class))
            .map(|(class, face_idx, plane)| (class.as_u8(), face_idx, plane))
            .chain(
                set.face_owner
                    .iter()
                    .map(|plane| (FACE_OWNER, GLOBAL, plane)),
            )
    };
    let n_planes = u16::try_from(planes().count()).ok()?;
    if n_planes > MAX_PLANES {
        return None;
    }

    let mut bytes = Vec::new();
    bytes.extend(MAGIC);
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend([set.capability as u8, 0]);
    bytes.extend(set.mask_w.to_le_bytes());
    bytes.extend(set.mask_h.to_le_bytes());
    bytes.extend(n_faces.to_le_bytes());
    bytes.extend(n_planes.to_le_bytes());
    bytes.extend(set.impl_version.to_le_bytes());
    bytes.extend(set.faceset_hash);
    bytes.extend(models_len.to_le_bytes());
    bytes.extend(models.as_bytes());
    for face in &set.faces {
        bytes.extend(face.face_id.0.to_le_bytes());
    }
    let mut offset = 0_u64;
    for (class, face_idx, plane) in planes() {
        let len = area(plane.w, plane.h)?;
        if plane.data.len() != len
            || (face_idx == GLOBAL && (plane.w, plane.h) != (set.mask_w, set.mask_h))
            || !(0.0..=1.0).contains(&plane.confidence)
            || !plane.to_analysis.m.iter().flatten().all(|v| v.is_finite())
        {
            return None;
        }
        bytes.push(class);
        bytes.extend(face_idx.to_le_bytes());
        bytes.push(plane.source as u8);
        bytes.extend(plane.confidence.to_le_bytes());
        bytes.extend(plane.w.to_le_bytes());
        bytes.extend(plane.h.to_le_bytes());
        for v in plane.to_analysis.m.into_iter().flatten() {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(offset.to_le_bytes());
        offset += len as u64;
    }
    bytes
        .try_reserve_exact(usize::try_from(offset).ok()?)
        .ok()?;
    for (_, _, plane) in planes() {
        bytes.extend_from_slice(&plane.data);
    }
    Some(bytes)
}

fn take<'a>(input: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, tail) = input.split_at_checked(len)?;
    *input = tail;
    Some(head)
}

fn read<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    take(input, N)?.try_into().ok()
}

struct PlaneRecord<'a> {
    class: Option<MaskClass>,
    face: Option<usize>,
    source: MaskSource,
    confidence: f32,
    w: u32,
    h: u32,
    affine: Affine2,
    data: &'a [u8],
}

fn decode(mut input: &[u8]) -> Option<MaskSet> {
    if take(&mut input, 4)? != MAGIC || u16::from_le_bytes(read(&mut input)?) != VERSION {
        return None;
    }
    let [capability, flags] = read(&mut input)?;
    let capability = Capability::from_u8(capability)?;
    let mask_w = u32::from_le_bytes(read(&mut input)?);
    let mask_h = u32::from_le_bytes(read(&mut input)?);
    area(mask_w, mask_h)?;
    let n_faces = u16::from_le_bytes(read(&mut input)?);
    let n_planes = u16::from_le_bytes(read(&mut input)?);
    if flags != 0 || n_faces > MAX_FACES || n_planes > MAX_PLANES {
        return None;
    }
    let impl_version = u32::from_le_bytes(read(&mut input)?);
    let faceset_hash = read(&mut input)?;
    let models_len = usize::from(u16::from_le_bytes(read(&mut input)?));
    let models = std::str::from_utf8(take(&mut input, models_len)?).ok()?;
    if !models.is_empty() && !models.split(';').all(model_label) {
        return None;
    }
    let mut face_table = take(&mut input, usize::from(n_faces) * 8)?;
    let plane_table = take(&mut input, usize::from(n_planes) * PLANE_RECORD_LEN)?;
    let records = decode_planes(plane_table, input, (mask_w, mask_h), n_faces)?;

    let mut set = MaskSet {
        capability,
        faceset_hash,
        mask_w,
        mask_h,
        global: BTreeMap::new(),
        faces: Vec::with_capacity(usize::from(n_faces)),
        face_owner: None,
        models: models
            .split(';')
            .filter(|model| !model.is_empty())
            .map(str::to_owned)
            .collect(),
        impl_version,
    };
    for _ in 0..n_faces {
        set.faces.push(FaceMasks {
            face_id: FaceId(u64::from_le_bytes(read(&mut face_table)?)),
            planes: BTreeMap::new(),
        });
    }
    for record in records {
        let plane = MaskPlane::new(
            record.w,
            record.h,
            record.affine,
            Arc::from(record.data),
            record.confidence,
            record.source,
        );
        match (record.class, record.face) {
            (None, _) => set.face_owner = Some(plane),
            (Some(class), None) => {
                set.global.insert(class, plane);
            }
            (Some(class), Some(idx)) => {
                set.faces.get_mut(idx)?.planes.insert(class, plane);
            }
        }
    }
    Some(set)
}

fn decode_planes<'a>(
    table: &[u8],
    data: &'a [u8],
    mask_dims: (u32, u32),
    n_faces: u16,
) -> Option<Vec<PlaneRecord<'a>>> {
    let mut records = Vec::with_capacity(table.len() / PLANE_RECORD_LEN);
    let mut seen = BTreeSet::new();
    let mut remaining = data;
    for mut row in table.chunks_exact(PLANE_RECORD_LEN) {
        let [code] = read(&mut row)?;
        let idx = u16::from_le_bytes(read(&mut row)?);
        if !seen.insert((code, idx)) || (idx != GLOBAL && (idx >= n_faces || code == FACE_OWNER)) {
            return None;
        }
        let class = if code == FACE_OWNER {
            None
        } else {
            Some(MaskClass::from_u8(code).filter(|&class| stored_class(class))?)
        };
        let [source] = read(&mut row)?;
        let source = MaskSource::from_u8(source)?;
        let confidence = f32::from_le_bytes(read(&mut row)?);
        let w = u32::from_le_bytes(read(&mut row)?);
        let h = u32::from_le_bytes(read(&mut row)?);
        if !(0.0..=1.0).contains(&confidence) || (idx == GLOBAL && (w, h) != mask_dims) {
            return None;
        }
        let mut m = [[0.0; 3]; 2];
        for v in m.iter_mut().flatten() {
            *v = f32::from_le_bytes(read(&mut row)?);
            if !v.is_finite() {
                return None;
            }
        }
        let offset = u64::from_le_bytes(read(&mut row)?);
        // Sequential ranges prevent overlapping planes from multiplying the decoded allocation.
        if offset != (data.len() - remaining.len()) as u64 {
            return None;
        }
        let pixels = take(&mut remaining, area(w, h)?)?;
        records.push(PlaneRecord {
            class,
            face: (idx != GLOBAL).then_some(usize::from(idx)),
            source,
            confidence,
            w,
            h,
            affine: Affine2 { m },
            data: pixels,
        });
    }
    remaining.is_empty().then_some(records)
}
