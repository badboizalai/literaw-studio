//! Khớp EXIF → profile lens (REQ-P10-02, plan §2.3). Clean-room: chỉ theo spec và định dạng DB công khai.

use super::db::{CameraEntry, LensDb};
use super::{ExifLensQuery, LensMatch, LensMatchReason, LensProfile};
use std::collections::{BTreeMap, BTreeSet};

const THRESHOLD: f64 = 0.8;
const TIE_MARGIN: f64 = 0.02;
pub(super) const CROP_TOLERANCE: f64 = 0.96;

/// Từ có trong tên DB nhưng hãng thường bỏ trong EXIF. Không thêm số đời (II, III) hay từ phân biệt
/// hai lens cùng tiêu cự và khẩu độ (DX, Macro). `sal`: xem `order_code`.
const OMITTED_IN_EXIF: [(&str, &[&str]); 5] = [
    ("olympus", &["zuiko", "digital", "ed", "pro", "ez"]),
    ("panasonic", &["asph", "mega", "power", "ois"]),
    ("nikon", &["af", "s", "nikkor"]),
    ("sony", &["sal"]),
    ("minolta", &["af"]),
];
/// Trừ vào J cho mỗi từ bị bỏ; 0,5 · 0,05 > `TIE_MARGIN` nên tên thiếu ít từ hơn thắng.
const OMITTED_COST: f64 = 0.05;

/// Dải `(đầu, cuối)`; một giá trị đơn ⇒ hai đầu bằng nhau.
type Span = Option<(f64, f64)>;

#[derive(Debug, Default)]
struct Name {
    tokens: BTreeSet<String>,
    focal: Span,
    aperture: Span,
}

/// Chữ thường; cụm chữ, cụm số (kèm `.`), và `-` `/` `:` đứng riêng; ký tự khác là dấu ngăn.
fn atoms(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    let mut chars = s.chars().flat_map(char::to_lowercase).peekable();
    while let Some(mut c) = chars.next() {
        // "2,8/21": dấu phẩy thập phân
        if c == ',' && open && chars.peek().is_some_and(char::is_ascii_digit) {
            c = '.';
        }
        let digit = c.is_ascii_digit() || c == '.';
        if c.is_ascii_lowercase() || digit {
            match out.last_mut() {
                // "55mmF2.8" (Fuji, Nikon): `mm` luôn kết thúc cụm
                Some(last)
                    if open
                        && last != "mm"
                        && last.starts_with(|f: char| f.is_ascii_digit()) == digit =>
                {
                    last.push(c);
                }
                // "M.Zuiko" là hai từ, như "M.12mm" trong EXIF
                _ if c == '.' => {
                    open = false;
                    continue;
                }
                _ => out.push(c.to_string()),
            }
            open = true;
        } else {
            if matches!(c, '-' | '/' | ':') {
                out.push(c.to_string());
            }
            open = false;
        }
    }
    out
}

/// `N` hoặc `N-M` bắt đầu tại `i` ⇒ (dải, vị trí sau dải).
fn span(a: &[String], i: usize) -> Option<((f64, f64), usize)> {
    let num = |i: usize| a.get(i)?.parse::<f64>().ok().filter(|v| v.is_finite());
    let lo = num(i)?;
    match num(i + 2).filter(|_| a.get(i + 1).is_some_and(|s| s == "-")) {
        Some(hi) => Some(((lo, hi), i + 3)),
        None => Some(((lo, lo), i + 1)),
    }
}

fn is(a: &[String], i: usize, want: &str) -> bool {
    a.get(i).is_some_and(|s| s == want)
}

/// Khẩu độ ghi rõ tại `i`: `f/?N(-M)`, `1:N(-M)` hoặc `1/N(-M)`.
fn aperture(a: &[String], i: usize) -> Option<((f64, f64), usize)> {
    let f = is(a, i, "f");
    let start = i + usize::from(f) + usize::from(f && is(a, i + 1, "/"));
    if is(a, start, "1") && (is(a, start + 1, ":") || is(a, start + 1, "/")) {
        return span(a, start + 2);
    }
    span(a, start).filter(|_| f)
}

/// Mã đặt hàng Sony "(SAL50F14)" ⇒ một từ `sal`; để nguyên thì "F14" bị đọc thành khẩu độ.
fn order_code(s: &str) -> String {
    match s.split_once("(SAL") {
        Some((head, tail)) => format!("{head} sal {}", tail.split_once(')').map_or("", |t| t.1)),
        None => s.to_owned(),
    }
}

/// Tách tiêu cự và khẩu độ khỏi token tên: `56mm f/1.4`, `56/1.4`, `20/F1.7`, `1:2.8/24-70`, `2.8/21`.
fn parse_name(s: &str) -> Name {
    let a = atoms(&order_code(s));
    let mut name = Name::default();
    let mut i = 0;
    while i < a.len() {
        // "Macro 1:1" đứng sau khẩu độ là tỉ lệ phóng đại
        if let Some((v, end)) = aperture(&a, i).filter(|_| a[i] == "f" || name.aperture.is_none()) {
            name.aperture = Some(v);
            i = end;
            if is(&a, end, "/")
                && let Some((v, end)) = span(&a, end + 1)
            {
                name.focal = Some(v);
                i = end + usize::from(is(&a, end, "mm"));
            }
            continue;
        }
        if let Some((v, end)) = span(&a, i) {
            let mm = is(&a, end, "mm");
            let end = end + usize::from(mm);
            let slash = is(&a, end, "/");
            let explicit = slash && aperture(&a, end + 1).is_some();
            if slash
                && !explicit
                && name.focal.is_none()
                && name.aperture.is_none()
                && let Some((w, end)) = span(&a, end + 1)
            {
                // "56/1.4" hoặc "1.4/56": số lớn hơn là tiêu cự
                let (focal, n) = if mm || v.0 >= w.0 { (v, w) } else { (w, v) };
                name.focal = Some(focal);
                name.aperture = Some(n);
                i = end + usize::from(is(&a, end, "mm"));
                continue;
            }
            if mm || explicit {
                name.focal = Some(v);
                i = end;
                continue;
            }
        }
        if !matches!(a[i].as_str(), "-" | "/" | ":") {
            name.tokens.insert(a[i].clone());
        }
        i += 1;
    }
    name
}

fn norm(s: &str) -> String {
    let mut a = atoms(s);
    a.retain(|t| !matches!(t.as_str(), "-" | "/" | ":"));
    a.join(" ")
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let union = a.union(b).count();
    if union == 0 {
        return 1.0; // "35mm f/2" và "Hãng 35mm f/2": không còn gì để phân biệt
    }
    #[allow(clippy::cast_precision_loss)] // vài chục token
    {
        a.intersection(b).count() as f64 / union as f64
    }
}

/// J khi EXIF chỉ thiếu những từ mà `maker` hay bỏ (`OMITTED_IN_EXIF`) và không thừa từ nào.
fn omitted_words_score(
    maker: &BTreeSet<String>,
    exif: &BTreeSet<String>,
    db: &BTreeSet<String>,
) -> Option<f64> {
    let (_, words) = OMITTED_IN_EXIF.iter().find(|(m, _)| maker.contains(*m))?;
    let missing: Vec<_> = db.difference(exif).collect();
    let known = exif.is_subset(db) && missing.iter().all(|w| words.contains(&w.as_str()));
    known.then(|| missing.iter().fold(1.0, |j, _| j - OMITTED_COST))
}

impl LensDb {
    /// Profile khớp nhất, hoặc `None` khi dưới ngưỡng / hòa (không đoán).
    // shortcut: tách token mọi lens ở mỗi lần gọi; lập chỉ mục khi bench T-P10-16 vượt 5 ms.
    #[must_use]
    pub fn find(&self, exif: &ExifLensQuery) -> Option<LensMatch> {
        let camera = self.camera(&exif.cam_maker, &exif.cam_model);
        let crop = self.crop_factor(exif)?;
        let usable = |l: &&LensProfile| {
            // lens không có dữ liệu hiệu chuẩn/thẻ focal ⇒ dải lấy từ tên
            let (lo, hi) = if l.focal_range.1.is_finite() {
                l.focal_range
            } else {
                parse_name(&l.model).focal.unwrap_or(l.focal_range)
            };
            crop >= CROP_TOLERANCE * l.crop_factor
                && exif
                    .focal_mm
                    .is_none_or(|f| f >= lo - 1e-3 && f <= hi + 1e-3)
        };

        let lens_model = exif.lens_model.as_deref().unwrap_or("").trim();
        if lens_model.is_empty() {
            return self.fixed_lens(camera?, usable);
        }

        let query = parse_name(lens_model);
        self.by_name(&query, camera, usable).or_else(|| {
            // Leica Q ghi "28.0 mm f/1.7", DB đặt tên lens theo máy. Tên có thêm từ (bộ chuyển đổi) thì không đoán
            if !query.tokens.is_empty() {
                return None;
            }
            self.fixed_lens(camera?, |l| {
                let (lo, hi) = l.focal_range;
                let aperture = parse_name(&l.model).aperture;
                usable(l)
                    && query
                        .focal
                        .is_none_or(|q| q.0 >= lo - 1e-3 && q.1 <= hi + 1e-3)
                    && (aperture.is_none() || aperture == query.aperture)
            })
        })
    }

    fn by_name(
        &self,
        query: &Name,
        camera: Option<&CameraEntry>,
        usable: impl Fn(&&LensProfile) -> bool,
    ) -> Option<LensMatch> {
        let mounts = camera
            .map(|c| self.compatible(&c.mounts))
            .unwrap_or_default();
        // cùng id có thể được hiệu chuẩn trên nhiều crop: giữ bản điểm cao nhất rồi crop sát nhất
        let mut best: BTreeMap<&str, (f64, bool, &LensProfile)> = BTreeMap::new();
        for lens in self.profiles().iter().filter(usable) {
            let mut name = parse_name(&lens.model);
            if name.focal != query.focal || name.aperture != query.aperture {
                continue;
            }
            // tên hãng thường chỉ có ở một phía
            let maker = parse_name(&lens.maker).tokens;
            name.tokens.retain(|t| !maker.contains(t));
            let mut query_tokens = query.tokens.clone();
            query_tokens.retain(|t| !maker.contains(t));

            let exact = query_tokens == name.tokens;
            // tên không ghi đủ tiêu cự và khẩu độ thì không có gì xác nhận: chỉ nhận tên trùng hẳn
            if !exact && (name.focal.is_none() || name.aperture.is_none()) {
                continue;
            }
            let mount = lens.mounts.iter().any(|m| mounts.contains(m.as_str()));
            let mut j = jaccard(&query_tokens, &name.tokens);
            if mount && let Some(k) = omitted_words_score(&maker, &query_tokens, &name.tokens) {
                j = j.max(k);
            }
            // tiêu cự + khẩu độ đã khớp (hoặc tên trùng hẳn) ⇒ 0,2 + 0,15
            let score = 0.5 * j + 0.35 + if mount { 0.15 } else { 0.0 };
            let entry = best.entry(&lens.id).or_insert((score, exact, lens));
            if (score, lens.crop_factor) > (entry.0, entry.2.crop_factor) {
                *entry = (score, exact, lens);
            }
        }

        let mut ranked: Vec<_> = best.into_values().collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let &(score, exact, lens) = ranked.first()?;
        if score < THRESHOLD - 1e-9 || ranked.get(1).is_some_and(|r| score - r.0 < TIE_MARGIN) {
            return None;
        }
        let reason = if exact {
            LensMatchReason::Exact
        } else {
            LensMatchReason::Token
        };
        Some(lens_match(lens, score, reason))
    }

    /// `(profile_id, tên hiển thị)` dùng được trên `mount` (kể cả mount tương thích), xếp theo tên.
    /// `None` ⇒ toàn bộ.
    #[must_use]
    pub fn list_for_mount(&self, mount: Option<&str>) -> Vec<(String, String)> {
        let mounts = mount.map(|m| self.compatible(&[m.to_owned()]));
        let mut list: Vec<_> = self
            .profiles()
            .iter()
            .filter(|l| {
                mounts
                    .as_ref()
                    .is_none_or(|ms| l.mounts.iter().any(|m| ms.contains(m.as_str())))
            })
            .map(|l| (l.id.clone(), l.model.clone()))
            .collect();
        list.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        list.dedup();
        list
    }

    fn camera(&self, maker: &str, model: &str) -> Option<&CameraEntry> {
        let (maker, model) = (norm(maker), norm(model));
        let any = |main: &str, aliases: &[String], want: &str| {
            norm(main) == want || aliases.iter().any(|a| norm(a) == want)
        };
        // LibRaw rút gọn tên hãng: "OM Digital" ⇐ "OM Digital Solutions"
        let short = format!("{maker} ");
        self.cameras().iter().find(|c| {
            (any(&c.maker, &c.maker_aliases, &maker) || norm(&c.maker).starts_with(&short))
                && any(&c.model, &c.model_aliases, &model)
        })
    }

    /// Crop factor của máy theo DB, thiếu thì từ hai tiêu cự EXIF.
    pub(super) fn crop_factor(&self, exif: &ExifLensQuery) -> Option<f64> {
        self.camera(&exif.cam_maker, &exif.cam_model)
            .map(|c| c.crop_factor)
            .or_else(|| Some(exif.focal35_mm? / exif.focal_mm?))
            .filter(|c| c.is_finite() && *c > 0.0)
    }

    fn compatible(&self, mounts: &[String]) -> BTreeSet<String> {
        let compat = mounts.iter().filter_map(|m| self.mounts().get(m)).flatten();
        mounts.iter().chain(compat).cloned().collect()
    }

    /// EXIF không có `LensModel`, hoặc tên không khớp lens nào: chỉ máy ống liền, và chỉ khi mount có đúng một lens.
    fn fixed_lens(
        &self,
        camera: &CameraEntry,
        usable: impl Fn(&&LensProfile) -> bool,
    ) -> Option<LensMatch> {
        // quy ước DB lensfun: mount của máy ống liền bắt đầu bằng chữ thường
        let fixed: Vec<&String> = camera
            .mounts
            .iter()
            .filter(|m| m.starts_with(char::is_lowercase))
            .collect();
        let mut found: Vec<&LensProfile> = self
            .profiles()
            .iter()
            .filter(|l| l.mounts.iter().any(|m| fixed.contains(&m)))
            .filter(usable)
            .collect();
        found.sort_by(|a, b| b.crop_factor.total_cmp(&a.crop_factor));
        let lens = *found.first()?;
        found
            .iter()
            .all(|l| l.id == lens.id)
            .then(|| lens_match(lens, 1.0, LensMatchReason::CompactFixedLens))
    }
}

fn lens_match(lens: &LensProfile, score: f64, reason: LensMatchReason) -> LensMatch {
    LensMatch {
        profile_id: lens.id.clone(),
        display_name: lens.model.clone(),
        #[allow(clippy::cast_possible_truncation)] // điểm trong [0, 1]
        score: score.min(1.0) as f32,
        reason,
    }
}
