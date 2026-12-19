//! `spike-ai-bench` CLI (manual arg parsing: no extra dependency). See `--help`.
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use spike_ai_bench::{
    backend::BackendKind,
    bench::{Config, run, verify_lock_dir},
    sysinfo,
};

const HELP: &str = "spike-ai-bench [--models-dir D --ref-dir D --backend ort-cpu|ort-dml|winml|tract] \
[--prec fp32|fp16] [--threads N] [--runs 100] [--warmup 10] [--ort-lib PATH] [--device IDX] \
[--machine WSL] [--label reference|decision|ci-smoke] [--overlay-dir D] [--lock models.lock.json] [--out FILE.json]\n\
Subcommands:\n  verify-lock --lock FILE --models-dir DIR\n  list-adapters\n  winml-probe [--model PATH] [--ref-dir DIR] [--winml-device high-perf|min-power|directx|default|cpu] [--runs 100] [--warmup 10] [--out FILE.json]\n\
Env: ORT_DYLIB_PATH, SPIKE_FORCE_GPU_FAIL=1, SPIKE_DML_DEVICE=<idx>, SPIKE_DML_WARP=1, SPIKE_WINML_DEVICE=<mode>";

fn parse_kv(
    args: impl Iterator<Item = String>,
) -> Result<std::collections::HashMap<String, String>> {
    let mut iter = args;
    let mut kv = std::collections::HashMap::new();
    while let Some(k) = iter.next() {
        let v = iter
            .next()
            .ok_or_else(|| anyhow!("missing value for {k}\n{HELP}"))?;
        kv.insert(k.trim_start_matches("--").to_owned(), v);
    }
    Ok(kv)
}

fn main() -> Result<()> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    if let Some(first) = raw.first().map(String::as_str) {
        if first == "list-adapters" {
            let adapters = sysinfo::enumerate_dxgi_adapters();
            println!("{}", serde_json::to_string_pretty(&adapters)?);
            return Ok(());
        }
        if first == "winml-probe" {
            #[cfg(feature = "winml")]
            {
                let kv = parse_kv(raw.into_iter().skip(1))?;
                let model = kv.get("model").map(PathBuf::from);
                let ref_dir = kv.get("ref-dir").map(PathBuf::from);
                let pref = kv
                    .get("winml-device")
                    .map(|s| {
                        spike_ai_bench::backend::winml::WinMlDevicePref::parse(s)
                            .ok_or_else(|| anyhow!("unknown --winml-device: {s}"))
                    })
                    .transpose()?
                    .unwrap_or_else(spike_ai_bench::backend::winml::WinMlDevicePref::from_env);
                let runs = kv.get("runs").map_or(Ok(100_usize), |v| {
                    v.parse::<usize>().map_err(|e| anyhow!("--runs: {e}"))
                })?;
                let warmup = kv.get("warmup").map_or(Ok(10_usize), |v| {
                    v.parse::<usize>().map_err(|e| anyhow!("--warmup: {e}"))
                })?;
                let res = serde_json::to_string_pretty(&spike_ai_bench::bench::run_winml_probe(
                    model.as_deref(),
                    ref_dir.as_deref(),
                    pref,
                    warmup,
                    runs,
                )?)?;
                match kv.get("out") {
                    Some(p) => std::fs::write(p, res)?,
                    None => println!("{res}"),
                }
                return Ok(());
            }
            #[cfg(not(feature = "winml"))]
            {
                return Err(anyhow!(
                    "winml-probe requires building with `--features winml`"
                ));
            }
        }
        if first == "verify-lock" {
            let kv = parse_kv(raw.into_iter().skip(1))?;
            let lock = kv
                .get("lock")
                .ok_or_else(|| anyhow!("--lock required for verify-lock\n{HELP}"))?;
            let dir = kv
                .get("models-dir")
                .ok_or_else(|| anyhow!("--models-dir required for verify-lock\n{HELP}"))?;
            let checked =
                verify_lock_dir(PathBuf::from(lock).as_path(), PathBuf::from(dir).as_path())?;
            for (name, sha) in &checked {
                println!("OK  {sha}  {name}");
            }
            return Ok(());
        }
    }

    let kv = parse_kv(raw.into_iter())?;
    let get = |k: &str| kv.get(k).cloned();
    let need = |k: &str| get(k).ok_or_else(|| anyhow!("--{k} required\n{HELP}"));
    let num = |k: &str, d: usize| {
        get(k).map_or(Ok(d), |v| {
            v.parse::<usize>().map_err(|e| anyhow!("--{k}: {e}"))
        })
    };
    let device = get("device")
        .map(|v| v.parse::<u32>().map_err(|e| anyhow!("--device: {e}")))
        .transpose()?;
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
        device,
    };
    let res = serde_json::to_string_pretty(&run(&cfg)?)?;
    match get("out") {
        Some(p) => std::fs::write(p, res)?,
        None => println!("{res}"),
    }
    Ok(())
}
