//! SPEC-P10 khớp lens (REQ-P10-02, plan §2.3). DB và EXIF là dữ liệu tổng hợp tự viết.

#![allow(clippy::expect_used, clippy::format_collect, clippy::too_many_lines)] // test: bảng dữ liệu dài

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

/// Máy "Body" hãng `cam_maker`, crop 1, cùng mount với mọi `(hãng, tên)` trong `lenses`.
fn brand_db(cam_maker: &str, lenses: &[(&str, &str)]) -> LensDb {
    let lenses: String = lenses
        .iter()
        .map(|(maker, model)| {
            format!("<lens><maker>{maker}</maker><model>{model}</model><mount>X</mount><cropfactor>1</cropfactor></lens>")
        })
        .collect();
    let camera = format!(
        "<camera><maker>{cam_maker}</maker><model>Body</model><mount>X</mount><cropfactor>1</cropfactor></camera>"
    );
    LensDb::parse(format!("<lensdatabase>{camera}{lenses}</lensdatabase>").as_bytes()).expect("db")
}

/// `(tên EXIF, tiêu cự, vị trí lens mong đợi)`
fn check_brand(cam: &str, lenses: &[(&str, &str)], cases: &[(&str, f64, Option<usize>)]) {
    let db = brand_db(cam, lenses);
    for &(exif, focal, want) in cases {
        let got = db.find(&query(cam, "Body", exif, focal));
        let want = want.map(|i| format!("lf:{}/{}", lenses[i].0, lenses[i].1));
        assert_eq!(got.map(|m| m.profile_id), want, "{exif:?}");
    }
}

// TC-INT-OPT-001 (phần đơn vị): từ mà hãng bỏ khi ghi EXIF không làm trượt; tiêu cự, khẩu độ, đời lens vẫn phải khớp.
#[test]
fn olympus_exif_names() {
    let lenses = [
        "Olympus M.Zuiko Digital ED 12mm f/2.0",
        "Olympus M.Zuiko Digital ED 12-50mm f/3.5-6.3 EZ",
        "Olympus M.Zuiko Digital ED 7-14mm f/2.8 Pro",
        "Olympus M.Zuiko Digital ED 14-42mm f/3.5-5.6",
        "Olympus M.Zuiko Digital ED 14-42mm f/3.5-5.6 L",
        "Olympus M.Zuiko Digital 14-42mm f/3.5-5.6 II",
        "Olympus M.Zuiko Digital ED 14-42mm f/3.5-5.6 II R",
        "Olympus M.Zuiko Digital ED 14-42mm f/3.5-5.6 EZ",
        "Olympus M.Zuiko Digital ED 75-300mm f/4.8-6.7 II",
        "Olympus Zuiko Digital ED 14-54mm f/2.8-3.5",
    ]
    .map(|model| ("Olympus", model));
    check_brand(
        "Olympus",
        &lenses,
        &[
            ("OLYMPUS M.12mm F2.0", 12.0, Some(0)),
            ("OLYMPUS M.12-50mm F3.5-6.3", 38.0, Some(1)),
            ("OLYMPUS M.7-14mm F2.8", 14.0, Some(2)),
            // bản không hậu tố có trong DB thì thắng EZ
            ("OLYMPUS M.14-42mm F3.5-5.6", 29.0, Some(3)),
            ("OLYMPUS M.14-42mm F3.5-5.6 L", 29.0, Some(4)),
            ("OLYMPUS M.14-42mm F3.5-5.6 II", 29.0, Some(5)),
            ("OLYMPUS M.14-42mm F3.5-5.6 II R", 29.0, Some(6)),
            ("OLYMPUS M.14-42mm F3.5-5.6 EZ", 29.0, Some(7)),
            ("OLYMPUS 14-54mm F2.8-3.5", 14.0, Some(9)),
            // khẩu độ khác; không ghi khẩu độ; DB chỉ có đời II; không phải "M."
            ("OLYMPUS M.12mm F1.8", 12.0, None),
            ("OLYMPUS 14-42mm Lens", 25.0, None),
            ("OLYMPUS M.75-300mm F4.8-6.7", 100.0, None),
            ("OLYMPUS 7-14mm F2.8", 14.0, None),
        ],
    );
    // không xác nhận được mount thì không nới
    let mut q = query("Other", "Unknown", "OLYMPUS M.12mm F2.0", 12.0);
    q.focal35_mm = Some(12.0);
    assert!(brand_db("Olympus", &lenses).find(&q).is_none());
}

// TC-INT-OPT-001 (phần đơn vị)
#[test]
fn panasonic_exif_names() {
    let lenses = [
        "Lumix G Vario 12-32mm f/3.5-5.6 Asph. Mega OIS",
        "Lumix G Vario 14-42mm f/3.5-5.6 II Asph. Mega OIS",
        "Leica DG Summilux 25mm f/1.4 Asph.",
        "Leica DG Summilux 25mm f/1.4 II",
    ]
    .map(|model| ("Panasonic", model));
    check_brand(
        "Panasonic",
        &lenses,
        &[
            ("LUMIX G VARIO 12-32/F3.5-5.6", 14.0, Some(0)),
            ("LUMIX G VARIO 14-42/F3.5-5.6 II", 29.0, Some(1)),
            ("LEICA DG SUMMILUX 25/F1.4", 25.0, Some(2)),
            // DB chỉ có đời II
            ("LUMIX G VARIO 14-42/F3.5-5.6", 29.0, None),
        ],
    );
}

// TC-INT-OPT-001 (phần đơn vị)
#[test]
fn nikon_exif_names() {
    let lenses = [
        "Nikon AF-S Nikkor 50mm f/1.4G",
        "Nikon AF-S Nikkor 50mm f/1.4G 160",
        "Nikon AF Nikkor 50mm f/1.4D",
        "Nikon AI-S Nikkor 50mm f/1.4",
        "Nikon AF-S DX Nikkor 35mm f/1.8G",
    ]
    .map(|model| ("Nikon", model));
    check_brand(
        "Nikon",
        &lenses,
        &[
            ("50mm f/1.4G", 50.0, Some(0)),
            ("50mm f/1.4D", 50.0, Some(2)),
            // thiếu chữ G/D; "DX" phân biệt hai lens 35mm khác nhau
            ("50mm f/1.4", 50.0, None),
            ("35mm f/1.8G", 35.0, None),
        ],
    );
}

// TC-INT-OPT-001 (phần đơn vị)
#[test]
fn sony_a_mount_exif_names() {
    check_brand(
        "Sony",
        &[
            ("Sony", "Sony DT 18-55mm f/3.5-5.6 SAM (SAL1855)"),
            ("Sony", "Sony 50mm f/1.4 (SAL50F14)"),
            ("Sony", "Sony 85mm f/1.4 (SAL85F14)"),
            ("Minolta", "Minolta AF 50mm f/1.4"),
            ("Minolta", "Minolta AF 50mm f/1.7"),
            ("Sigma", "Sigma 60mm f/2.8 DN"),
        ],
        &[
            ("DT 18-55mm F3.5-5.6 SAM", 24.0, Some(0)),
            // mã đặt hàng "SAL85F14" không phải khẩu độ f/14
            ("85mm F1.4", 85.0, Some(2)),
            ("50mm F1.7", 50.0, Some(4)),
            // tên không ghi hãng, Sony hay Minolta đều đúng ⇒ không đoán
            ("50mm F1.4", 50.0, None),
            // "E" là cách Sony đặt tên lens của mình; EXIF không nói đây là Sigma
            ("E 60mm F2.8", 60.0, None),
        ],
    );
}

// TC-INT-OPT-001 (phần đơn vị): LibRaw rút gọn hãng "OM Digital Solutions".
#[test]
fn shortened_camera_maker_is_the_same_camera() {
    let db = brand_db("OM Digital Solutions", &[("M", "M 56mm F1.4 DC")]);
    let found = |maker, model| {
        db.find(&query(maker, model, "56mm F1.4 DC", 56.0))
            .is_some()
    };
    assert!(found("OM Digital", "Body"));
    assert!(!found("OM Digit", "Body"));
    assert!(!found("OM Digital", "Body 2"));
    assert!(!found("", "Body"));
}

// TC-INT-OPT-001 (phần đơn vị): máy ống liền có ghi tên lens (Leica Q), DB đặt tên lens theo tên máy.
#[test]
fn fixed_lens_camera_with_a_lens_name() {
    let db = |model: &str| {
        LensDb::parse(
            format!(
                "<lensdatabase><camera><maker>L</maker><model>Q</model><mount>lQ</mount><cropfactor>1</cropfactor></camera>\
                 <lens><maker>L</maker><model>{model}</model><mount>lQ</mount><focal value=\"28\"/><cropfactor>1</cropfactor></lens></lensdatabase>"
            )
            .as_bytes(),
        )
        .expect("db")
    };
    for (lens, exif, focal, matches) in [
        ("L Q &amp; compatibles", "28.0 mm f/1.7", 28.0, true),
        ("L Q &amp; compatibles", "28.0 mm f/1.7 + WC", 28.0, false),
        // tên DB có ghi thì phải bằng
        ("L Q 28mm f/1.7", "28.0 mm f/2.8", 28.0, false),
        ("L Q &amp; compatibles", "50.0 mm f/1.7", 50.0, false),
        ("L Q &amp; compatibles", "50.0 mm f/1.7", 28.0, false),
    ] {
        let got = db(lens).find(&query("L", "Q", exif, focal));
        assert_eq!(got.is_some(), matches, "{lens:?} <- {exif:?}: {got:?}");
        assert!(got.is_none_or(|m| m.reason == LensMatchReason::CompactFixedLens));
    }
}

// TC-INT-OPT-001 (phần đơn vị): mọi lens trong DB đi kèm của các hãng trên; bỏ bớt từ không được ra lens khác.
#[test]
fn bundled_db_names_without_brand_words_never_match_another_lens() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/lensfun-db");
    let (db, errors) = LensDb::load(&[dir]);
    assert!(errors.is_empty(), "{errors:?}");
    let dropped = [
        // giữ "EZ": 14-42mm bỏ "EZ" đi thì trùng tên một lens khác có trong DB
        ("Olympus", "Zuiko Digital ED Pro"),
        ("Panasonic", "Asph. Mega Power OIS"),
        ("Nikon", "Nikon AF-S AF Nikkor"),
        ("Sony", "Sony"),
        ("Minolta", "Minolta AF"),
    ];
    let (mut right, mut none, mut wrong) = (0, 0, Vec::new());
    for lens in db.profiles() {
        let Some((_, words)) = dropped.iter().find(|(maker, _)| *maker == lens.maker) else {
            continue;
        };
        let Some(cam) = db.cameras().iter().find(|c| {
            c.crop_factor >= lens.crop_factor && c.mounts.iter().any(|m| lens.mounts.contains(m))
        }) else {
            continue;
        };
        let exif: Vec<&str> = lens
            .model
            .split_whitespace()
            .map(|w| if w == "M.Zuiko" { "M." } else { w })
            .filter(|w| !w.starts_with("(SAL") && !words.split(' ').any(|d| d == *w))
            .collect();
        let exif = exif.join(" ");
        let mut q = query(&cam.maker, &cam.model, &exif, 0.0);
        q.focal_mm = None;
        match db.find(&q) {
            Some(m) if m.profile_id == lens.id => right += 1,
            Some(m) => wrong.push((exif, lens.id.clone(), m.profile_id)),
            None => none += 1,
        }
    }
    assert!(
        wrong.is_empty(),
        "đúng {right}, không khớp {none}, sai {}: {wrong:#?}",
        wrong.len()
    );
}
