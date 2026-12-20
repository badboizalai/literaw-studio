//! SPEC-P10 parser DB lensfun (TC-UNIT-OPT-001, AC-P10-01). DB ở đây là dữ liệu tổng hợp tự viết.
#![allow(clippy::float_cmp, clippy::unwrap_used)] // số đọc nguyên văn; unwrap trong test
use literaw_core::optics::db::{LensDb, MAX_DB_FILE_BYTES};
use literaw_core::optics::{DistortionModel, LensDbError, TcaModel};
use std::fmt::Write as _;
use std::path::PathBuf;

const OK: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE lensdatabase SYSTEM "lensfun-database.dtd">
<lensdatabase version="2">
  <!-- chú thích -->
  <mount><name>Acme X</name><compat>M42</compat></mount>
  <camera>
    <maker>Acme</maker><maker lang="en">ACME Corp</maker>
    <model>Acme One</model><model lang="en">One</model>
    <mount>Acme X</mount><cropfactor>1.5</cropfactor>
  </camera>
  <lens>
    <maker>Acme</maker>
    <model>Acme 24-70mm f/2.8 &amp; &#73;I</model>
    <mount>Acme X</mount>
    <cropfactor>1.5</cropfactor>
    <aspect-ratio>4:3</aspect-ratio>
    <calibration>
      <distortion model="ptlens" focal="24" a="0.01" b="-0.02" c="0.003"/>
      <distortion model="poly3" focal="35" k1="-0.01"/>
      <distortion model="poly5" focal="70" k1="0.01" k2="0.002"/>
      <distortion model="acm" focal="70" k1="9"/>
      <tca model="linear" focal="24" kr="1.0002" kb="0.9999"/>
      <tca model="poly3" focal="35" vr="1.001" bb="0.0001"></tca>
      <vignetting model="pa" focal="24" aperture="2.8" distance="10" k1="-0.5" k2="0.1" k3="-0.02"/>
    </calibration>
  </lens>
</lensdatabase>"#;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("literaw-lensdb-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn lens(model: &str, cal: &str) -> String {
    format!(
        "<lensdatabase><lens><maker>Acme</maker><model>{model}</model><mount>Acme X</mount>\
         <cropfactor>1.5</cropfactor><calibration>{cal}</calibration></lens></lensdatabase>"
    )
}

// TC-UNIT-OPT-001
#[test]
fn reads_camera_lens_calibration() {
    let db = LensDb::parse(OK.as_bytes()).unwrap();

    assert_eq!(db.mounts()["Acme X"], ["M42"]);
    let cam = &db.cameras()[0];
    assert_eq!(
        (cam.maker.as_str(), cam.model.as_str()),
        ("Acme", "Acme One")
    );
    assert_eq!(cam.maker_aliases, ["ACME Corp"]);
    assert_eq!(cam.model_aliases, ["One"]);
    assert_eq!(cam.mounts, ["Acme X"]);
    assert!((cam.crop_factor - 1.5).abs() < 1e-12);

    let l = &db.profiles()[0];
    assert_eq!(l.model, "Acme 24-70mm f/2.8 & II");
    assert_eq!(l.id, "lf:Acme/Acme 24-70mm f/2.8 & II");
    assert!((l.calib_aspect - 4.0 / 3.0).abs() < 1e-12);
    assert_eq!(l.focal_range, (24.0, 70.0));
    assert_eq!(l.aperture_min, None);
    assert_eq!(l.distortion.len(), 3, "mô hình lạ (acm) bị bỏ qua");
    assert_eq!(
        l.distortion[0].model,
        DistortionModel::Ptlens {
            a: 0.01,
            b: -0.02,
            c: 0.003
        }
    );
    assert_eq!(l.distortion[1].model, DistortionModel::Poly3 { k1: -0.01 });
    assert_eq!(
        l.distortion[2].model,
        DistortionModel::Poly5 {
            k1: 0.01,
            k2: 0.002
        }
    );
    assert_eq!(
        l.tca[0].model,
        TcaModel::Linear {
            k_r: 1.0002,
            k_b: 0.9999
        }
    );
    // thứ tự [b, c, v]; hệ số thiếu: b = c = 0, v = 1
    assert_eq!(
        l.tca[1].model,
        TcaModel::Poly3 {
            r: [0.0, 0.0, 1.001],
            b: [0.0001, 0.0, 1.0]
        }
    );
    let v = &l.vignetting[0];
    assert_eq!((v.focal, v.aperture, v.distance), (24.0, 2.8, 10.0));
    assert_eq!(v.model.k, [-0.5, 0.1, -0.02]);
}

// TC-UNIT-OPT-001
#[test]
fn focal_and_aperture_elements() {
    let xml = lens("A", "").replace(
        "<calibration>",
        r#"<focal min="10" max="20"/><aperture min="1.8" max="22"/><calibration>"#,
    );
    let db = LensDb::parse(xml.as_bytes()).unwrap();
    let l = &db.profiles()[0];
    assert_eq!((l.focal_range, l.aperture_min), ((10.0, 20.0), Some(1.8)));
    assert!((l.calib_aspect - 1.5).abs() < 1e-12);
}

// TC-UNIT-OPT-001
#[test]
fn non_finite_or_garbage_coefficient_drops_only_that_lens() {
    for bad in ["NaN", "inf", "-inf", "1e999", "x", ""] {
        let d = format!(r#"<distortion model="poly3" focal="24" k1="{bad}"/>"#);
        let xml = format!(
            "<lensdatabase>{}{}</lensdatabase>",
            inner(&lens("Bad", &d)),
            inner(&lens("Good", ""))
        );
        let db = LensDb::parse(xml.as_bytes()).unwrap();
        let models: Vec<_> = db.profiles().iter().map(|l| l.model.as_str()).collect();
        assert_eq!(models, ["Good"], "k1={bad:?}");
    }
}

fn inner(xml: &str) -> &str {
    &xml["<lensdatabase>".len()..xml.len() - "</lensdatabase>".len()]
}

fn hostile() -> Vec<Vec<u8>> {
    let deep = format!(
        "<lensdatabase>{}{}</lensdatabase>",
        "<a>".repeat(10_000),
        "</a>".repeat(10_000)
    );
    let mut bomb = String::from("<!DOCTYPE lensdatabase [<!ENTITY a0 \"aaaaaaaaaa\">");
    for i in 1..10 {
        let _ = write!(
            bomb,
            "<!ENTITY a{i} \"{}\">",
            format!("&a{};", i - 1).repeat(10)
        );
    }
    bomb.push_str("]><lensdatabase><lens><maker>&a9;</maker></lens></lensdatabase>");
    let text = |s: &str| format!("<lensdatabase><lens><maker>{s}</maker></lens></lensdatabase>");
    let mut v: Vec<Vec<u8>> = [
        bomb,
        "<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///etc/passwd\">]><lensdatabase>&e;</lensdatabase>"
            .into(),
        "<!DOCTYPE lensdatabase []><lensdatabase/>".into(),
        text("&undefined;"),
        text("&#0;"),
        text("&#xD800;"),
        text("&#99999999999;"),
        "<lensdatabase><lens a=\"&e;\"/></lensdatabase>".into(),
        deep,
        "<a>".repeat(10_000),
        String::new(),
        "rác".into(),
        "<html/>".into(),
        "<lensdatabase>".into(),
        "<lensdatabase><lens></lensdatabase>".into(),
        "<lensdatabase></lens></lensdatabase>".into(),
        "<lensdatabase/><lensdatabase/>".into(),
        "<lensdatabase><lens a=\"1\" a=\"2\"/></lensdatabase>".into(),
        "<lensdatabase><lens a=1/></lensdatabase>".into(),
        "<lensdatabase><![CDATA[".into(),
        "<lensdatabase><!-- ".into(),
        "<lensdatabase><".into(),
        "<lensdatabase>&".into(),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect();
    v.push(b"<lensdatabase>\xff\xfe</lensdatabase>".to_vec());
    v.push(vec![0; 4096]);
    v
}

// TC-UNIT-OPT-001
#[test]
fn hostile_files_are_rejected_without_panic() {
    for (i, data) in hostile().iter().enumerate() {
        assert!(
            matches!(LensDb::parse(data), Err(LensDbError::Invalid(_))),
            "ca {i}"
        );
    }
}

// TC-UNIT-OPT-001
#[test]
fn size_limit_and_huge_attribute() {
    let big = vec![b' '; MAX_DB_FILE_BYTES + 1];
    assert!(matches!(LensDb::parse(&big), Err(LensDbError::TooLarge)));
    // thuộc tính khổng lồ nhưng dưới trần: không panic, hệ số rác ⇒ loại lens
    let cal = format!(
        r#"<distortion model="poly3" focal="24" k1="{}"/>"#,
        "9".repeat(1 << 20)
    );
    assert!(
        LensDb::parse(lens("A", &cal).as_bytes())
            .unwrap()
            .profiles()
            .is_empty()
    );
}

// TC-UNIT-OPT-001
#[test]
fn load_skips_bad_files_and_user_dir_wins() {
    let data = tmp("data");
    let user = tmp("user");
    // cùng tên lens, hai crop factor trong DB gốc: giữ cả hai
    std::fs::write(data.join("a.xml"), lens("Dup", "")).unwrap();
    std::fs::write(
        data.join("b.xml"),
        lens("Dup", "").replace(">1.5<", ">1.0<"),
    )
    .unwrap();
    std::fs::write(data.join("c.xml"), lens("Keep", "")).unwrap();
    std::fs::write(data.join("ATTRIBUTION.md"), "không phải XML").unwrap();
    let bad = hostile();
    for (i, x) in bad.iter().enumerate() {
        std::fs::write(data.join(format!("bad{i:02}.xml")), x).unwrap();
    }
    std::fs::File::create(data.join("huge.xml"))
        .unwrap()
        .set_len(MAX_DB_FILE_BYTES as u64 + 1)
        .unwrap();

    let (db, errors) = LensDb::load(std::slice::from_ref(&data));
    assert_eq!(db.profiles().len(), 3);
    assert_eq!(errors.len(), bad.len() + 1);
    assert!(
        errors
            .iter()
            .any(|(p, e)| p.ends_with("huge.xml") && matches!(e, LensDbError::TooLarge))
    );

    std::fs::write(
        user.join("mine.xml"),
        lens("Dup", "").replace(">1.5<", ">2.0<"),
    )
    .unwrap();
    let missing = user.join("không-tồn-tại");
    let (db, errors) = LensDb::load(&[data.clone(), user.clone(), missing]);
    assert_eq!(errors.len(), bad.len() + 1, "thư mục thiếu không phải lỗi");
    let dup: Vec<f64> = db
        .profiles()
        .iter()
        .filter(|l| l.model == "Dup")
        .map(|l| l.crop_factor)
        .collect();
    assert_eq!(dup, [2.0]);
    assert_eq!(db.profiles().len(), 2);

    let _ = std::fs::remove_dir_all(data);
    let _ = std::fs::remove_dir_all(user);
}
