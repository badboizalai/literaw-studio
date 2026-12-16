//! `spike-ai-bench` CLI (manual arg parsing: no extra dependency). See `--help`.
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use spike_ai_bench::{
    backend::BackendKind,
    bench::{Config, run},
};

const HELP: &str = "spike-ai-bench --models-dir D --ref-dir D --backend ort-cpu|ort-dml|tract [--prec fp32|fp16] \
[--threads N] [--runs 100] [--warmup 10] [--ort-lib PATH] [--machine WSL] [--label reference|decision|ci-smoke] \
[--overlay-dir D] [--lock models.lock.json] [--out FILE.json]\nEnv: ORT_DYLIB_PATH, SPIKE_FORCE_GPU_FAIL=1, SPIKE_DML_DEVICE=<idx>";

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut kv = std::collections::HashMap::new();
    while let Some(k) = args.next() {
        if k == "--help" || k == "-h" {
            println!("{HELP}");
            return Ok(());
        }
        let v = args
            .next()
            .ok_or_else(|| anyhow!("missing value for {k}\n{HELP}"))?;
        kv.insert(k.trim_start_matches("--").to_owned(), v);
    }
    let get = |k: &str| kv.get(k).cloned();
    let need = |k: &str| get(k).ok_or_else(|| anyhow!("--{k} required\n{HELP}"));
    let num = |k: &str, d: usize| {
        get(k).map_or(Ok(d), |v| {
            v.parse::<usize>().map_err(|e| anyhow!("--{k}: {e}"))
        })
    };
    let cfg = Config {
        models_dir: PathBuf::from(need("models-dir")?),
        ref_dir: PathBuf::from(need("ref-dir")?),
        backend: BackendKind::parse(&need("backend")?).ok_or_else(|| anyhow!("unknown backend"))?,
        fp16: get("prec").is_some_and(|p| p == "fp16"),
        threads: num("threads", 4)?,
        runs: num("runs", 100)?,
        warmup: num("warmup", 10)?,
        ort_lib: get("ort-lib").map(PathBuf::from),
        machine: get("machine").unwrap_or_else(|| "WSL".into()),
        label: get("label").unwrap_or_else(|| "reference".into()),
        overlay_dir: get("overlay-dir").map(PathBuf::from),
        lock: get("lock").map(PathBuf::from),
    };
    let res = serde_json::to_string_pretty(&run(&cfg)?)?;
    match get("out") {
        Some(p) => std::fs::write(p, res)?,
        None => println!("{res}"),
    }
    Ok(())
}
