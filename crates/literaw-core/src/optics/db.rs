//! Parser DB lensfun XML (REQ-P10-01, NFR-032). Clean-room: định dạng XML công khai, không đọc mã lensfun.
//! Không xử lý DTD/entity: DOCTYPE có subset nội bộ hoặc entity ngoài 5 entity chuẩn ⇒ bỏ cả tệp.

use super::{
    CalibDistortion, CalibTca, CalibVignette, DistortionModel, LensDbError, LensProfile, TcaModel,
    VignetteModel,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

pub const MAX_DB_FILE_BYTES: usize = 8 * 1024 * 1024;
/// DB thật sâu 4 cấp.
const MAX_DEPTH: usize = 16;

#[derive(Clone, Debug)]
pub struct CameraEntry {
    pub maker: String,
    pub model: String,
    /// Các `<maker lang=…>` / `<model lang=…>`.
    pub maker_aliases: Vec<String>,
    pub model_aliases: Vec<String>,
    pub mounts: Vec<String>,
    pub crop_factor: f64,
}

#[derive(Clone, Debug, Default)]
pub struct LensDb {
    profiles: Vec<LensProfile>,
    cameras: Vec<CameraEntry>,
    /// mount → mount tương thích
    mounts: BTreeMap<String, Vec<String>>,
}

impl LensDb {
    /// Nạp mọi `*.xml` trong `dirs`; thư mục sau ghi đè mục trùng tên của thư mục trước
    /// (truyền DB kèm app trước, thư mục người dùng sau). Tệp hỏng bị bỏ và trả về để caller log.
    #[must_use]
    pub fn load(dirs: &[PathBuf]) -> (Self, Vec<(PathBuf, LensDbError)>) {
        let mut db = Self::default();
        let mut errors = Vec::new();
        for dir in dirs {
            let entries = match std::fs::read_dir(dir) {
                Ok(e) => e,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    errors.push((dir.clone(), LensDbError::Invalid(e.to_string())));
                    continue;
                }
            };
            let mut files: Vec<PathBuf> = entries
                .filter_map(|e| Some(e.ok()?.path()))
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")))
                // chỉ tệp thường: FIFO tên *.xml sẽ treo luồng nạp
                .filter(|p| p.is_file())
                .collect();
            files.sort(); // tất định (NFR-034)

            let mut layer = Self::default();
            for path in files {
                match read_capped(&path).and_then(|d| Self::parse(&d)) {
                    Ok(one) => layer.append(one),
                    Err(e) => errors.push((path, e)),
                }
            }
            db.overlay(layer);
        }
        (db, errors)
    }

    /// Một tệp DB. Lens/camera có số hỏng (NaN/Inf/không phải số) bị loại, phần còn lại giữ.
    ///
    /// # Errors
    /// `TooLarge` khi quá 8 MiB; `Invalid` khi XML hỏng, sâu quá mức hoặc có DTD/entity.
    pub fn parse(data: &[u8]) -> Result<Self, LensDbError> {
        if data.len() > MAX_DB_FILE_BYTES {
            return Err(LensDbError::TooLarge);
        }
        let text = std::str::from_utf8(data).map_err(invalid)?;
        let root = read_tree(text)?;
        let mut db = Self::default();
        for node in &root.children {
            match node.name.as_str() {
                "mount" => {
                    if let Some(name) = node.text_of("name") {
                        db.mounts.insert(name, node.texts("compat"));
                    }
                }
                "camera" => db.cameras.extend(camera(node)),
                "lens" => db.profiles.extend(lens(node)),
                _ => {}
            }
        }
        Ok(db)
    }

    #[must_use]
    pub fn profiles(&self) -> &[LensProfile] {
        &self.profiles
    }

    #[must_use]
    pub fn cameras(&self) -> &[CameraEntry] {
        &self.cameras
    }

    #[must_use]
    pub fn mounts(&self) -> &BTreeMap<String, Vec<String>> {
        &self.mounts
    }

    fn append(&mut self, other: Self) {
        self.profiles.extend(other.profiles);
        self.cameras.extend(other.cameras);
        self.mounts.extend(other.mounts);
    }

    fn overlay(&mut self, top: Self) {
        let ids: HashSet<&str> = top.profiles.iter().map(|l| l.id.as_str()).collect();
        self.profiles.retain(|l| !ids.contains(l.id.as_str()));
        let cams: HashSet<(&str, &str)> = top
            .cameras
            .iter()
            .map(|c| (c.maker.as_str(), c.model.as_str()))
            .collect();
        self.cameras
            .retain(|c| !cams.contains(&(c.maker.as_str(), c.model.as_str())));
        self.append(top);
    }
}

fn invalid(e: impl std::fmt::Display) -> LensDbError {
    LensDbError::Invalid(e.to_string())
}

fn read_capped(path: &Path) -> Result<Vec<u8>, LensDbError> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .map_err(invalid)?
        .take(MAX_DB_FILE_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(invalid)?;
    Ok(data) // `parse` kiểm trần
}

#[derive(Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    fn texts(&self, name: &str) -> Vec<String> {
        self.all(name)
            .map(|c| c.text.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect()
    }

    /// Bản không có `lang` là tên chính; thiếu thì lấy bản đầu.
    fn text_of(&self, name: &str) -> Option<String> {
        let c = self
            .all(name)
            .find(|c| c.attr("lang").is_none())
            .or_else(|| self.all(name).next())?;
        Some(c.text.trim().to_owned()).filter(|t| !t.is_empty())
    }

    fn aliases(&self, name: &str, main: &str) -> Vec<String> {
        let mut v = self.texts(name);
        v.retain(|t| t != main);
        v
    }
}

fn element(e: &BytesStart<'_>) -> Result<Node, LensDbError> {
    let mut node = Node {
        name: e.name().into_inner().to_owned(),
        ..Node::default()
    };
    for a in e.attributes() {
        let a = a.map_err(invalid)?;
        // `unescape` chỉ biết entity chuẩn và tham chiếu ký tự
        let value = quick_xml::escape::unescape(&a.value).map_err(invalid)?;
        node.attrs
            .push((a.key.into_inner().to_owned(), value.into_owned()));
    }
    Ok(node)
}

/// Cây phần tử của `<lensdatabase>`; không đệ quy.
fn read_tree(text: &str) -> Result<Node, LensDbError> {
    let mut reader = Reader::from_str(text);
    // phần tử 0 là nút ảo chứa gốc
    let mut stack = vec![Node::default()];
    loop {
        let top = stack.len() - 1;
        match reader.read_event().map_err(invalid)? {
            Event::Start(e) => {
                if stack.len() > MAX_DEPTH {
                    return Err(invalid("nesting too deep"));
                }
                stack.push(element(&e)?);
            }
            Event::Empty(e) => {
                let node = element(&e)?;
                stack[top].children.push(node);
            }
            Event::End(_) => {
                // reader đã kiểm tên thẻ đóng khớp thẻ mở
                let node = stack.pop().ok_or_else(|| invalid("unbalanced"))?;
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("unbalanced"))?
                    .children
                    .push(node);
            }
            Event::Text(t) => stack[top].text.push_str(&t),
            Event::CData(t) => stack[top].text.push_str(&t),
            Event::GeneralRef(r) => {
                if let Some(c) = r.resolve_char_ref().map_err(invalid)? {
                    stack[top].text.push(c);
                } else {
                    let s = quick_xml::escape::resolve_predefined_entity(&r)
                        .ok_or_else(|| invalid("custom entity"))?;
                    stack[top].text.push_str(s);
                }
            }
            // DB thật khai `<!DOCTYPE lensdatabase SYSTEM …>`: bỏ qua, không tải
            Event::DocType(d) => {
                if d.contains('[') {
                    return Err(invalid("DTD internal subset"));
                }
            }
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    match stack.pop() {
        Some(doc) if stack.is_empty() && doc.children.len() == 1 => doc
            .children
            .into_iter()
            .find(|r| r.name == "lensdatabase")
            .ok_or_else(|| invalid("root is not <lensdatabase>")),
        _ => Err(invalid("unclosed or missing root")),
    }
}

fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn positive(s: &str) -> Option<f64> {
    number(s).filter(|v| *v > 0.0)
}

/// Thuộc tính thiếu ⇒ `default`; có nhưng hỏng ⇒ `None` (loại cả lens).
fn coef(n: &Node, key: &str, default: f64) -> Option<f64> {
    n.attr(key).map_or(Some(default), number)
}

fn camera(n: &Node) -> Option<CameraEntry> {
    let maker = n.text_of("maker")?;
    let model = n.text_of("model")?;
    Some(CameraEntry {
        maker_aliases: n.aliases("maker", &maker),
        model_aliases: n.aliases("model", &model),
        mounts: n.texts("mount"),
        crop_factor: positive(&n.text_of("cropfactor")?)?,
        maker,
        model,
    })
}

/// `"3:2"` hoặc `"1.5"`.
fn aspect(s: &str) -> Option<f64> {
    match s.split_once(':') {
        Some((a, b)) => Some(positive(a)? / positive(b)?).filter(|v| v.is_finite()),
        None => positive(s),
    }
}

fn lens(n: &Node) -> Option<LensProfile> {
    let maker = n.text_of("maker")?;
    let model = n.text_of("model")?;
    let mut p = LensProfile {
        id: format!("lf:{maker}/{model}"),
        maker,
        model,
        mounts: n.texts("mount"),
        crop_factor: positive(&n.text_of("cropfactor")?)?,
        calib_aspect: n
            .text_of("aspect-ratio")
            .map_or(Some(1.5), |s| aspect(&s))?,
        focal_range: (0.0, f64::INFINITY),
        aperture_min: None,
        distortion: Vec::new(),
        tca: Vec::new(),
        vignetting: Vec::new(),
    };
    for c in n.all("calibration").flat_map(|c| &c.children) {
        calibration(c, &mut p)?;
    }

    let focals = p
        .distortion
        .iter()
        .map(|c| c.focal)
        .chain(p.tca.iter().map(|c| c.focal))
        .chain(p.vignetting.iter().map(|c| c.focal));
    let seen = focals.fold(None, |r: Option<(f64, f64)>, f| {
        Some(r.map_or((f, f), |(lo, hi)| (lo.min(f), hi.max(f))))
    });
    if let Some(r) = seen {
        p.focal_range = r;
    }
    if let Some(f) = n.all("focal").next() {
        p.focal_range = match f.attr("value") {
            Some(v) => (positive(v)?, positive(v)?),
            None => (positive(f.attr("min")?)?, positive(f.attr("max")?)?),
        };
    }
    if let Some(a) = n.all("aperture").next().and_then(|a| a.attr("min")) {
        p.aperture_min = Some(positive(a)?);
    }
    Some(p)
}

/// Mô hình không hỗ trợ (vd. `acm`) bị bỏ qua; số hỏng ⇒ `None`.
fn calibration(c: &Node, p: &mut LensProfile) -> Option<()> {
    if !matches!(c.name.as_str(), "distortion" | "tca" | "vignetting") {
        return Some(());
    }
    let focal = positive(c.attr("focal")?)?;
    match (c.name.as_str(), c.attr("model")) {
        ("distortion", Some(m)) => {
            let model = match m {
                "ptlens" => DistortionModel::Ptlens {
                    a: coef(c, "a", 0.0)?,
                    b: coef(c, "b", 0.0)?,
                    c: coef(c, "c", 0.0)?,
                },
                "poly3" => DistortionModel::Poly3 {
                    k1: coef(c, "k1", 0.0)?,
                },
                "poly5" => DistortionModel::Poly5 {
                    k1: coef(c, "k1", 0.0)?,
                    k2: coef(c, "k2", 0.0)?,
                },
                _ => return Some(()),
            };
            p.distortion.push(CalibDistortion { focal, model });
        }
        ("tca", Some(m)) => {
            let model = match m {
                "linear" => TcaModel::Linear {
                    k_r: coef(c, "kr", 1.0)?,
                    k_b: coef(c, "kb", 1.0)?,
                },
                "poly3" => TcaModel::Poly3 {
                    r: [
                        coef(c, "br", 0.0)?,
                        coef(c, "cr", 0.0)?,
                        coef(c, "vr", 1.0)?,
                    ],
                    b: [
                        coef(c, "bb", 0.0)?,
                        coef(c, "cb", 0.0)?,
                        coef(c, "vb", 1.0)?,
                    ],
                },
                _ => return Some(()),
            };
            p.tca.push(CalibTca { focal, model });
        }
        ("vignetting", Some("pa")) => p.vignetting.push(CalibVignette {
            focal,
            aperture: positive(c.attr("aperture")?)?,
            distance: positive(c.attr("distance")?)?,
            model: VignetteModel {
                k: [
                    coef(c, "k1", 0.0)?,
                    coef(c, "k2", 0.0)?,
                    coef(c, "k3", 0.0)?,
                ],
            },
        }),
        _ => {}
    }
    Some(())
}
