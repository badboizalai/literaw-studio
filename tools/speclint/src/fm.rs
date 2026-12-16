//! Front-matter parsing.
use serde_norway::Value;

pub struct FrontMatter {
    pub value: Value,
    /// 1-based line count of the front-matter block including delimiters.
    pub end_line: usize,
    pub lines: Vec<String>,
}

pub enum Parsed {
    Missing,
    Invalid,
    Ok(FrontMatter),
}

#[must_use]
pub fn parse(text: &str) -> Parsed {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Parsed::Missing;
    }
    let mut body = Vec::new();
    let mut end = None;
    for (i, l) in lines.enumerate() {
        if l.trim_end() == "---" {
            end = Some(i + 2);
            break;
        }
        body.push(l.to_string());
    }
    let Some(end_line) = end else {
        return Parsed::Invalid;
    };
    match serde_norway::from_str::<Value>(&body.join("\n")) {
        Ok(v @ Value::Mapping(_)) => Parsed::Ok(FrontMatter {
            value: v,
            end_line,
            lines: body,
        }),
        _ => Parsed::Invalid,
    }
}

impl FrontMatter {
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.value.get(key)
    }
    #[must_use]
    pub fn str(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    /// 1-based line of a top-level key (defaults to 1).
    #[must_use]
    pub fn line_of(&self, key: &str) -> usize {
        let p = format!("{key}:");
        self.lines
            .iter()
            .position(|l| l.starts_with(&p))
            .map_or(1, |i| i + 2)
    }
}
