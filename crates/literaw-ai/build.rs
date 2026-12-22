//! Embeds `models/models.lock.json`; release builds keep `ship: true` entries only (REQ-M02-01).

use std::{env, error::Error, fs, path::Path};

use serde_json::Value;

const LOCK: &str = "../../models/models.lock.json";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={LOCK}");
    let mut lock: Value = serde_json::from_slice(&fs::read(LOCK)?)?;
    if env::var("PROFILE")? == "release" {
        lock["models"]
            .as_array_mut()
            .ok_or("models.lock.json has no models array")?
            .retain(|m| m["ship"] == true);
    }
    let out = Path::new(&env::var("OUT_DIR")?).join("models.lock.json");
    fs::write(out, serde_json::to_vec(&lock)?)?;
    Ok(())
}
