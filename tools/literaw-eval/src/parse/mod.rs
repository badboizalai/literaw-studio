//! Offline scoring for SPEC-M04 §5.3. See README.md for the input format.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod import;
mod metrics;
mod report;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use literaw_eval::{EvalError, Result};
use serde::{Deserialize, Serialize};

const USAGE: &str = "literaw-eval parse --set <nhãn.json> --preds <dự đoán.json>
    --capability full|reduced|basic --provider cpu|gpu --date YYYY-MM-DD
    [--format internal|cvat|label-studio] [--out reports] [--seed 1]";

fn invalid(message: &str) -> EvalError {
    EvalError::Invalid(message.to_owned())
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Capability {
    Full,
    Reduced,
    Basic,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Provider {
    Cpu,
    Gpu,
}

#[derive(Deserialize)]
struct LabelSet {
    images: Vec<LabelImage>,
}

#[derive(Clone, Deserialize)]
struct Subject {
    person_id: String,
    monk: u8,
    #[serde(default)]
    lighting: Option<String>,
    #[serde(default)]
    gender: Option<String>,
    #[serde(default)]
    age: Option<String>,
    #[serde(default)]
    makeup: Option<String>,
    #[serde(default = "default_cohort")]
    cohort: String,
}

fn default_cohort() -> String {
    "asian".into()
}

#[derive(Deserialize)]
struct LabelImage {
    image_id: String,
    #[serde(flatten)]
    subject: Subject,
    labels: Grid,
}

#[derive(Deserialize)]
struct Predictions {
    capability: Capability,
    provider: Provider,
    images: Vec<Prediction>,
}

#[derive(Deserialize)]
struct Prediction {
    image_id: String,
    mask_res: Grid,
    full_res: Grid,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Plane {
    Inline(Vec<u8>),
    File(PathBuf),
    #[serde(skip_deserializing)]
    Regions(Vec<import::Region>),
}

#[derive(Deserialize)]
struct Grid {
    width: usize,
    height: usize,
    planes: BTreeMap<String, Plane>,
}

impl Grid {
    fn dimensions(&self) -> [usize; 2] {
        [self.width, self.height]
    }

    fn area(&self) -> Result<usize> {
        self.width
            .checked_mul(self.height)
            .filter(|&n| n > 0 && n <= 8192 * 8192)
            .ok_or_else(|| invalid("kích thước lưới mask không hợp lệ"))
    }

    fn read_plane(&self, class: &str, base: &Path) -> Result<Option<Vec<u8>>> {
        let area = self.area()?;
        let Some(plane) = self.planes.get(class) else {
            return Ok(None);
        };
        let data = match plane {
            Plane::Inline(data) => data.clone(),
            Plane::File(file) => {
                use std::io::Read;
                let mut data = Vec::with_capacity(area);
                std::fs::File::open(base.join(file))?
                    .take(area as u64 + 1)
                    .read_to_end(&mut data)?;
                data
            }
            Plane::Regions(regions) => import::rasterize(regions, self.dimensions(), area)?,
        };
        if data.len() != area {
            return Err(invalid("số pixel R8 không khớp kích thước lưới"));
        }
        Ok(Some(data))
    }
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new("."))
}

fn match_predictions<'a>(
    labels: &[LabelImage],
    preds: &'a [Prediction],
) -> Result<BTreeMap<&'a str, &'a Prediction>> {
    let lookup: BTreeMap<_, _> = preds.iter().map(|p| (p.image_id.as_str(), p)).collect();
    let ids: BTreeSet<_> = labels.iter().map(|l| l.image_id.as_str()).collect();
    if labels.is_empty()
        || ids.len() != labels.len()
        || lookup.len() != preds.len()
        || !lookup.keys().copied().eq(ids)
        || lookup.contains_key("")
    {
        return Err(invalid("ID nhãn và dự đoán phải khớp một-một"));
    }
    let mut monks = BTreeMap::new();
    for label in labels {
        let subject = &label.subject;
        if subject.person_id.is_empty()
            || !(1..=10).contains(&subject.monk)
            || monks
                .insert(&subject.person_id, subject.monk)
                .is_some_and(|monk| monk != subject.monk)
        {
            return Err(invalid(
                "ID người hoặc mức Monk không hợp lệ/không nhất quán",
            ));
        }
    }
    Ok(lookup)
}

fn valid_date(date: &str) -> bool {
    let [year, month, day] = date.as_bytes().split(|&b| b == b'-').collect::<Vec<_>>()[..] else {
        return false;
    };
    [year, month, day]
        .into_iter()
        .zip([4, 2, 2])
        .all(|(part, width)| part.len() == width && part.iter().all(u8::is_ascii_digit))
        && (b"01".as_slice()..=b"12".as_slice()).contains(&month)
        && (b"01".as_slice()..=b"31".as_slice()).contains(&day)
}

pub(super) fn run(args: &[String]) -> Result<ExitCode> {
    let usage = || invalid(USAGE);
    let mut options = BTreeMap::new();
    let pairs = args.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return Err(usage());
    }
    for pair in pairs {
        if options.insert(pair[0].as_str(), pair[1].as_str()).is_some() {
            return Err(usage());
        }
    }
    let labels_path = Path::new(options.remove("--set").ok_or_else(usage)?);
    let preds_path = Path::new(options.remove("--preds").ok_or_else(usage)?);
    let capability = match options.remove("--capability") {
        Some("full") => Capability::Full,
        Some("reduced") => Capability::Reduced,
        Some("basic") => Capability::Basic,
        _ => return Err(usage()),
    };
    let provider = match options.remove("--provider") {
        Some("cpu") => Provider::Cpu,
        Some("gpu") => Provider::Gpu,
        _ => return Err(usage()),
    };
    let date = options
        .remove("--date")
        .filter(|d| valid_date(d))
        .ok_or_else(usage)?;
    let out = Path::new(options.remove("--out").unwrap_or("reports"));
    let seed = options
        .remove("--seed")
        .unwrap_or("1")
        .parse()
        .map_err(|_| usage())?;
    let format = options.remove("--format").unwrap_or("internal");
    if !options.is_empty() {
        return Err(usage());
    }
    let labels = import::read_labels(&std::fs::read_to_string(labels_path)?, format)?;
    let preds: Predictions =
        serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(preds_path)?))?;
    if (preds.capability, preds.provider) != (capability, provider) {
        return Err(invalid("cấp/provider của dự đoán không khớp tham số"));
    }

    let lookup = match_predictions(&labels.images, &preds.images)?;
    let mut samples = Vec::with_capacity(labels.images.len());
    for label in &labels.images {
        let pred = lookup[label.image_id.as_str()];
        label.labels.area()?;
        if label.labels.dimensions() != pred.full_res.dimensions()
            || pred.mask_res.width > pred.full_res.width
            || pred.mask_res.height > pred.full_res.height
        {
            return Err(invalid("lưới A03/A04 không khớp nhãn full-res"));
        }
        let bases = [parent(labels_path), parent(preds_path)];
        samples.push(report::Sample {
            subject: &label.subject,
            mask_res: metrics::score(&label.labels, &pred.mask_res, bases, capability, 1)?,
            full_res: metrics::score(&label.labels, &pred.full_res, bases, capability, 2)?,
        });
    }
    let report = report::evaluate(&samples, capability, provider, seed);
    std::fs::create_dir_all(out)?;
    let stem = format!("bias-m04-{date}");
    std::fs::write(
        out.join(format!("{stem}.json")),
        serde_json::to_string_pretty(&report)?,
    )?;
    std::fs::write(out.join(format!("{stem}.md")), report.markdown())?;
    println!("gate: {}", report.verdict());
    Ok(match report.verdict() {
        "pass" => ExitCode::SUCCESS,
        "fail" => ExitCode::from(2),
        _ => ExitCode::from(3),
    })
}
