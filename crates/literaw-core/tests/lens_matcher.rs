//! SPEC-P10 khớp lens (REQ-P10-02, plan §2.3). DB và EXIF là dữ liệu tổng hợp tự viết.

#![allow(clippy::expect_used, clippy::too_many_lines)] // test: bảng dữ liệu dài

use literaw_core::optics::db::LensDb;
use literaw_core::optics::{ExifLensQuery, LensMatchReason};

const DB: &str = r#"<lensdatabase>
  <mount><name>Canon RF</name><compat>Canon EF</compat></mount>
  <mount><name>Canon EF</name></mount>
  <mount><name>Nikon Z</name></mount>
  <mount><name>acmeC1</name></mount>
  <camera><maker>Canon</maker><model>Canon EOS R5</model><mount>Canon RF</mount><cropfactor>1</cropfactor></camera>
  <camera><maker>Canon</maker><model>Canon EOS 90D</model><mount>Canon EF</mount><cropfactor>1.6</cropfactor></camera>
  <camera><maker>Nikon Corporation</maker><maker lang="en">Nikon</maker><model>NIKON Z 6</model><model lang="en">Z 6</model><mount>Nikon Z</mount><cropfactor>1</cropfactor></camera>
  <camera><maker>Acme</maker><model>C1</model><mount>acmeC1</mount><cropfactor>2.7</cropfactor></camera>
  <lens><maker>Canon</maker><model>Canon EF 24-70mm f/2.8L II USM</model><mount>Canon EF</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Canon</maker><model>Canon EF 24-70mm f/4L IS USM</model><mount>Canon EF</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Canon</maker><model>Canon EF 70-200mm f/2.8L IS II USM</model><mount>Canon EF</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Canon</maker><model>Canon EF 70-200mm f/2.8L IS III USM</model><mount>Canon EF</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Canon</maker><model>Canon EF 50mm f/1.8 STM</model><mount>Canon EF</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Canon</maker><model>Canon EF 50mm f/1.8 STM</model><mount>Canon EF</mount><cropfactor>1.6</cropfactor></lens>
  <lens><maker>Nikon</maker><model>Nikkor Z 24-70mm f/4 S</model><mount>Nikon Z</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Nikon</maker><model>Nikkor Z 50mm f/1.8 S</model><mount>Nikon Z</mount><cropfactor>1</cropfactor></lens>
  <lens><maker>Acme</maker><model>Acme C1 &amp; compatibles</model><mount>acmeC1</mount><cropfactor>2.7</cropfactor></lens>
</lensdatabase>"#;

fn db() -> LensDb {
    LensDb::parse(DB.as_bytes()).expect("synthetic db")
}

fn query(maker: &str, model: &str, lens: &str, focal: f64) -> ExifLensQuery {
    ExifLensQuery {
        cam_maker: maker.into(),
        cam_model: model.into(),
        lens_model: Some(lens.into()).filter(|s: &String| !s.is_empty()),
        focal_mm: Some(focal),
        focal35_mm: None,
        aperture: None,
        distance_m: None,
    }
}

// TC-INT-OPT-001 (phần đơn vị): bảng EXIF tổng hợp 200 dòng.
#[test]
fn synthetic_exif_table_of_200_rows() {
    let cams = [
        ("Canon", "Canon EOS R5"),
        ("CANON", "canon  eos r5"),
        ("Canon", "Canon EOS 90D"),
        ("NIKON CORPORATION", "NIKON Z 6"),
        ("Nikon", "Z 6"),
    ];
    // (tên EXIF, tiêu cự, hệ máy, id mong đợi)
    let lenses: [(&str, f64, &str, Option<&str>); 20] = [
        (
            "EF24-70mm f/2.8L II USM",
            35.0,
            "c",
            Some("lf:Canon/Canon EF 24-70mm f/2.8L II USM"),
        ),
        (
            "Canon EF 24-70mm f/2.8L II USM",
            24.0,
            "c",
            Some("lf:Canon/Canon EF 24-70mm f/2.8L II USM"),
        ),
        (
            "EF24-70mm F2.8L II USM",
            70.0,
            "c",
            Some("lf:Canon/Canon EF 24-70mm f/2.8L II USM"),
        ),
        (
            "EF24-70mm f/4L IS USM",
            50.0,
            "c",
            Some("lf:Canon/Canon EF 24-70mm f/4L IS USM"),
        ),
        (
            "EF70-200mm f/2.8L IS II USM",
            135.0,
            "c",
            Some("lf:Canon/Canon EF 70-200mm f/2.8L IS II USM"),
        ),
        (
            "EF70-200mm f/2.8L IS III USM",
            200.0,
            "c",
            Some("lf:Canon/Canon EF 70-200mm f/2.8L IS III USM"),
        ),
        // thiếu "III"/"II": hai ứng viên bằng điểm ⇒ không đoán
        ("EF70-200mm f/2.8L IS USM", 100.0, "c", None),
        (
            "EF50mm f/1.8 STM",
            50.0,
            "c",
            Some("lf:Canon/Canon EF 50mm f/1.8 STM"),
        ),
        ("EF50mm f/1.4 USM", 50.0, "c", None),
        ("EF85mm f/1.8 USM", 85.0, "c", None),
        ("EF24-105mm f/4L IS USM", 50.0, "c", None),
        // tiêu cự ngoài dải của lens
        ("EF50mm f/1.8 STM", 85.0, "c", None),
        (
            "NIKKOR Z 24-70mm f/4 S",
            24.0,
            "n",
            Some("lf:Nikon/Nikkor Z 24-70mm f/4 S"),
        ),
        (
            "Nikkor Z 24-70mm F4 S",
            70.0,
            "n",
            Some("lf:Nikon/Nikkor Z 24-70mm f/4 S"),
        ),
        (
            "NIKKOR Z 50mm f/1.8 S",
            50.0,
            "n",
            Some("lf:Nikon/Nikkor Z 50mm f/1.8 S"),
        ),
        (
            "NIKKOR Z50mmF1.8 S",
            50.0,
            "n",
            Some("lf:Nikon/Nikkor Z 50mm f/1.8 S"),
        ),
        ("NIKKOR Z 85mm f/1.8 S", 85.0, "n", None),
        ("NIKKOR Z 24-70mm f/2.8 S", 50.0, "n", None),
        ("Unknown Lens", 50.0, "c", None),
        ("", 50.0, "c", None),
    ];
    let db = db();
    let mut rows = 0;
    for (cam_maker, cam_model) in cams {
        let system = if cam_maker.to_lowercase().starts_with("canon") {
            "c"
        } else {
            "n"
        };
        for (lens, focal, lens_system, expected) in lenses {
            for name in [lens.to_owned(), format!("  {}  ", lens.to_uppercase())] {
                rows += 1;
                let got = db.find(&query(cam_maker, cam_model, name.trim_end(), focal));
                // lens khác hệ mount: J = 1 cũng chỉ đạt 0,85, nên bỏ qua trong bảng này
                if system != lens_system {
                    continue;
                }
                assert_eq!(
                    got.as_ref().map(|m| m.profile_id.as_str()),
                    expected,
                    "{cam_model} + {name:?} @{focal}: {got:?}"
                );
            }
        }
    }
    assert_eq!(rows, 200);
}

#[test]
fn reasons_and_scores() {
    let db = db();
    let exact = db
        .find(&query("Canon", "Canon EOS R5", "EF50mm f/1.8 STM", 50.0))
        .expect("exact");
    assert_eq!(exact.reason, LensMatchReason::Exact);
    assert!((exact.score - 1.0).abs() < 1e-6);
    assert_eq!(exact.display_name, "Canon EF 50mm f/1.8 STM");

    let token = db
        .find(&query("Canon", "Canon EOS R5", "EF24-70mm f/2.8L II", 50.0))
        .expect("token");
    assert_eq!(token.reason, LensMatchReason::Token);
    assert!(token.score >= 0.8 && token.score < 1.0);
}

// TC-INT-OPT-001: tên viết tắt "56/1.4" (Viltrox, Zeiss, Leica) không có `mm`/`f` vẫn phải so tiêu cự và khẩu độ.
#[test]
fn shorthand_names_never_match_another_aperture_or_focal() {
    let db = |lens: &str| {
        LensDb::parse(
            format!(
                "<lensdatabase><mount><name>X</name></mount>\
                 <camera><maker>Fujifilm</maker><model>X-T5</model><mount>X</mount><cropfactor>1.5</cropfactor></camera>\
                 <lens><maker>M</maker><model>{lens}</model><mount>X</mount><cropfactor>1.5</cropfactor></lens></lensdatabase>"
            )
            .as_bytes(),
        )
        .expect("db")
    };
    // (tên trong DB, tên EXIF, tiêu cự, có khớp)
    for (lens, exif, focal, matches) in [
        ("AF 56/1.4 XF", "AF 56/1.2 XF", 56.0, false),
        ("AF 56/1.4 XF", "AF 56/1.4 XF", 56.0, true),
        ("AF 56/1.4 XF", "AF 56mm f/1.4 XF", 56.0, true),
        ("AF 56mm f/1.4 XF", "AF 56/1.2 XF", 56.0, false),
        ("AF 56/1.4 XF", "AF 55/1.4 XF", 56.0, false),
        // khẩu độ viết trước, tỉ lệ 1:N, dấu phẩy thập phân
        (
            "Elmarit SL 1:2.8/24-70 ASPH",
            "Elmarit SL 1:2.8/24-90 ASPH",
            50.0,
            false,
        ),
        (
            "Elmarit SL 1:2.8/24-70 ASPH",
            "Elmarit SL 1:2.8/24-70",
            50.0,
            true,
        ),
        ("Distagon T* 2,8/21 ZE", "Distagon T* 2.8/21 ZE", 21.0, true),
        (
            "Distagon T* 2,8/21 ZE",
            "Distagon T* 1,8/21 ZE",
            21.0,
            false,
        ),
        (
            "Flektogon MC II 4/20mm",
            "Flektogon MC II 2.8/20mm",
            20.0,
            false,
        ),
        ("MD Rokkor 35mm 1/2.8", "MD Rokkor 35mm f/2.8", 35.0, true),
        ("MD Rokkor 35mm 1/2.8", "MD Rokkor 35mm 1/1.8", 35.0, false),
        ("Lumix G 20mm f/1.7", "LUMIX G 20/F1.7", 20.0, true),
        // "1:1" là tỉ lệ phóng đại, không phải khẩu độ
        (
            "Tele Macro 90mm f/2.8 1:1",
            "Tele Macro 90mm f/3.5 1:1",
            90.0,
            false,
        ),
        (
            "Tele Macro 90mm f/2.8 1:1",
            "Tele Macro 90mm f/2.8",
            90.0,
            true,
        ),
        // DB không ghi khẩu độ/tiêu cự: chỉ nhận khi tên trùng hẳn
        (
            "Super Tele Pro 56mm XF",
            "Super Tele Pro 56mm f/1.2 XF",
            56.0,
            false,
        ),
        (
            "Super Tele Pro Macro XF",
            "Super Tele Pro Macro XF II",
            56.0,
            false,
        ),
        (
            "Super Tele Pro Macro XF",
            "Super Tele Pro Macro XF",
            56.0,
            true,
        ),
    ] {
        let got = db(lens).find(&query("Fujifilm", "X-T5", exif, focal));
        assert_eq!(got.is_some(), matches, "{lens:?} <- {exif:?}: {got:?}");
    }
}

#[test]
fn compact_camera_matches_fixed_lens_only_when_lens_model_is_empty() {
    let db = db();
    let m = db.find(&query("Acme", "C1", "", 10.0)).expect("fixed lens");
    assert_eq!(m.reason, LensMatchReason::CompactFixedLens);
    // máy đổi ống: không đoán dù mount chỉ có vài lens
    assert!(db.find(&query("Nikon", "Z 6", "", 50.0)).is_none());
}

#[test]
fn crop_rule_and_unknown_camera() {
    let db = db();
    let lens = "EF24-70mm f/2.8L II USM";
    // máy lạ: crop từ focal35/focal
    let mut q = query("Other", "X", lens, 35.0);
    assert!(db.find(&q).is_none(), "không biết crop ⇒ không đoán");
    q.focal35_mm = Some(35.0);
    assert!(db.find(&q).is_some(), "J = 1, không có mount: 0,85");
    // crop camera < 0,96 · crop hiệu chuẩn ⇒ loại
    let mut d = LensDb::parse(
        br"<lensdatabase><lens><maker>A</maker><model>A 35mm f/2</model><mount>m</mount><cropfactor>1.6</cropfactor></lens></lensdatabase>",
    )
    .expect("db");
    let mut q = query("Other", "X", "35mm f/2", 35.0);
    q.focal35_mm = Some(35.0);
    assert!(d.find(&q).is_none());
    q.focal35_mm = Some(56.0);
    assert!(d.find(&q).is_some());
    d = LensDb::default();
    assert!(d.find(&q).is_none());
}

#[test]
fn list_for_mount_includes_compatible_mounts_once() {
    let db = db();
    let rf = db.list_for_mount(Some("Canon RF"));
    assert_eq!(rf.len(), 5, "{rf:?}");
    assert!(rf.iter().all(|(id, _)| id.starts_with("lf:Canon/")));
    assert_eq!(db.list_for_mount(None).len(), 8);
    assert!(db.list_for_mount(Some("nope")).is_empty());
}
