//! `literaw-eval`: chấm dự đoán so với nhãn, chạy hoàn toàn offline.

mod parse;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use literaw_eval::model::{LabelSet, Nme34Map, PredSet};
use literaw_eval::report::{RESAMPLES, evaluate, to_markdown};
use literaw_eval::{EvalError, Result, import, score};

const USAGE: &str = "literaw-eval face --labels <tệp> --preds <tệp> --out <thư mục>
    [--format internal|cvat|label-studio] [--regions testdata/face/regions.json] [--seed 1]
Mã thoát: 0 pass · 1 lỗi · 2 fail (chặn release) · 3 không đủ dữ liệu";

fn run(args: &[String]) -> Result<ExitCode> {
    let usage = || EvalError::Invalid(format!("tham số sai\n{USAGE}"));
    let [cmd, rest @ ..] = args else {
        return Err(usage());
    };
    if cmd == "parse" {
        return parse::run(rest);
    }
    if cmd != "face" || rest.len() % 2 != 0 {
        return Err(usage());
    }
    let (mut labels, mut preds, mut out) = (None, None, None);
    let mut format = "internal";
    let mut regions = "testdata/face/regions.json";
    let mut seed = 1u64;
    for pair in rest.chunks_exact(2) {
        let value = pair[1].as_str();
        match pair[0].as_str() {
            "--labels" => labels = Some(value),
            "--preds" => preds = Some(value),
            "--out" => out = Some(PathBuf::from(value)),
            "--format" => format = value,
            "--regions" => regions = value,
            "--seed" => seed = value.parse().map_err(|_| usage())?,
            _ => return Err(usage()),
        }
    }
    let (Some(labels), Some(preds), Some(out)) = (labels, preds, out) else {
        return Err(usage());
    };
    let read = |p: &str| std::fs::read_to_string(Path::new(p));
    let text = read(labels)?;
    let labels: LabelSet = match format {
        "internal" => serde_json::from_str(&text)?,
        "cvat" => import::from_cvat_coco(&text)?,
        "label-studio" => import::from_label_studio(&text)?,
        _ => return Err(usage()),
    };
    let preds: PredSet = serde_json::from_str(&read(preds)?)?;
    let map = Nme34Map::from_regions_json(&read(regions)?)?;
    let report = evaluate(&score::score(&labels, &preds, &map)?, seed, RESAMPLES);
    std::fs::create_dir_all(&out)?;
    std::fs::write(
        out.join("face-eval.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    std::fs::write(out.join("face-eval.md"), to_markdown(&report))?;
    println!("gate: {}", report.gate.verdict);
    Ok(match report.gate.verdict.as_str() {
        "pass" => ExitCode::SUCCESS,
        "fail" => ExitCode::from(2),
        _ => ExitCode::from(3),
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run(&args).unwrap_or_else(|e| {
        eprintln!("literaw-eval: {e}");
        ExitCode::FAILURE
    })
}
