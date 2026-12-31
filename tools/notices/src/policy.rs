use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail, ensure};
use spdx::Expression;

pub const NPM_ALLOW: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "0BSD",
    "CC0-1.0",
    "OFL-1.1",
];

pub fn expression(value: Option<&str>) -> Result<Expression> {
    let value = value
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("missing SPDX license"))?;
    Expression::parse(value)
        .map_err(|error| anyhow!("invalid SPDX license {value:?}: {}", error.reason))
}

pub fn select(
    value: Option<&str>,
    allowed: impl Fn(&str) -> bool,
    texts: Option<&BTreeMap<String, BTreeSet<String>>>,
) -> Result<Expression> {
    let expression = expression(value)?;
    if !expression.evaluate(|req| allowed(&req.to_string())) {
        bail!("license {expression} is outside the allowlist");
    }
    if let Some(texts) = texts {
        ensure!(
            expression.evaluate(|req| {
                let id = req.to_string();
                allowed(&id) && texts.contains_key(&id)
            }),
            "license text missing for {expression}"
        );
    }
    Ok(expression)
}
