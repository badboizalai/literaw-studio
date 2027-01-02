//! SPEC-L02 §2.4 conversions and P02 target constraints.

use std::sync::OnceLock;

use literaw_core::nodes::curve::{MAX_POINTS, pchip::Pchip};
use literaw_core::params::{CurvePoints, params_schema};
use serde_json::{Number, Value, json};

use super::{Transform, XmpValue, parse_xmp_bool, parse_xmp_number};

pub(super) const SPLITS: &str = "curve.parametric.splits";
pub(super) const SPLIT_FIELDS: [&str; 3] = [
    "ParametricShadowSplit",
    "ParametricMidtoneSplit",
    "ParametricHighlightSplit",
];

pub(super) struct Converted {
    pub value: Value,
    pub clamped: bool,
}

pub(super) fn convert(
    raw: &XmpValue,
    transform: Option<&Transform>,
    target: &str,
) -> Result<Option<Converted>, ()> {
    let transform = transform.unwrap_or(&Transform::Id);
    if matches!(transform, Transform::Points255) {
        return points255(raw);
    }
    let XmpValue::Text(text) = raw else {
        return Err(());
    };
    let number = || parse_xmp_number(text).ok_or(());
    let value = match transform {
        Transform::Id => number()?,
        Transform::Const { when, value } => {
            if let Some(when) = when {
                let matches = if let Some(expected) = parse_xmp_bool(when) {
                    parse_xmp_bool(text).ok_or(())? == expected
                } else {
                    text == when
                };
                if !matches {
                    return Ok(None);
                }
            }
            *value
        }
        Transform::Scale { k } => k * number()?,
        Transform::Affine { a, b } => a.mul_add(number()?, *b),
        Transform::Div100 => number()? / 100.0,
        Transform::PiecewiseLinear { points } => interpolate(points, number()?).ok_or(())?,
        Transform::Enum { map } => {
            return Ok(Some(exact(Value::from(map.get(text).ok_or(())?.as_str()))));
        }
        Transform::Bool => return Ok(Some(exact(Value::from(parse_xmp_bool(text).ok_or(())?)))),
        Transform::Points255 => return Err(()),
    };
    constrained_number(target, value).map(Some)
}

fn exact(value: Value) -> Converted {
    Converted {
        value,
        clamped: false,
    }
}

fn target_schema(target: &str) -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    let root = SCHEMA.get_or_init(params_schema);
    target.split('.').fold(root, |node, part| {
        let property = &node["properties"][part];
        property["$ref"]
            .as_str()
            .and_then(|path| root.pointer(path.trim_start_matches('#')))
            .unwrap_or(property)
    })
}

#[allow(clippy::cast_possible_truncation, clippy::float_cmp)] // integer targets have small schema bounds
fn constrained_number(target: &str, number: f64) -> Result<Converted, ()> {
    let (bounded, integer) = match target {
        "wb.relative.temp_mired_delta" => (number.clamp(-200.0, 200.0), false),
        "wb.relative.tint_delta" => (number.clamp(-150.0, 150.0), true),
        _ => {
            let leaf = target_schema(target);
            let bounded = match (leaf["minimum"].as_f64(), leaf["maximum"].as_f64()) {
                (Some(min), Some(max)) => number.clamp(min, max),
                _ => number,
            };
            (bounded, leaf["type"] == "integer")
        }
    };
    if !bounded.is_finite() {
        return Err(());
    }
    let value = if integer {
        Value::from(bounded.round() as i64)
    } else {
        Value::Number(Number::from_f64(bounded).ok_or(())?)
    };
    Ok(Converted {
        value,
        clamped: number != bounded,
    })
}

fn interpolate(points: &[[f64; 2]], input: f64) -> Option<f64> {
    let x = input.abs();
    // Use the end segment outside the anchors so schema clamping can report the overshoot.
    let segment = points
        .windows(2)
        .find(|pair| x <= pair[1][0])
        .or_else(|| points.windows(2).last())?;
    let [x0, y0] = segment[0];
    let [x1, y1] = segment[1];
    Some(input.signum() * ((x - x0) / (x1 - x0)).mul_add(y1 - y0, y0))
}

#[allow(clippy::cast_possible_truncation, clippy::float_cmp)] // splits are validated as f32 by P02
pub(super) fn ordered_splits(input: [Option<f64>; 3]) -> [f64; 3] {
    let schema = target_schema(SPLITS);
    let mut splits = [0.0; 3];
    for (index, input) in input.into_iter().enumerate() {
        let range = &schema["prefixItems"][index];
        let default = schema["default"][index].as_f64().unwrap_or(0.0);
        let min = range["minimum"].as_f64().unwrap_or(0.0);
        let max = range["maximum"].as_f64().unwrap_or(1.0);
        let mut value = input.unwrap_or(default).clamp(min, max);
        if index > 0 {
            let previous = splits[index - 1] as f32;
            if (value as f32) <= previous {
                // P02 upper bounds increase, and an omitted split's default already fits.
                value = f64::from(previous.next_up());
            }
        }
        splits[index] = value;
    }
    splits
}

#[allow(clippy::cast_possible_truncation, clippy::float_cmp)] // normalized coordinates fit f32
fn points255(raw: &XmpValue) -> Result<Option<Converted>, ()> {
    let XmpValue::Seq(items) = raw else {
        return Err(());
    };
    let mut clamped = false;
    let mut points = Vec::with_capacity(items.len());
    for item in items {
        let (x, y) = item.split_once(',').ok_or(())?;
        let mut normalize = |coordinate: &str| -> Result<f64, ()> {
            let input = parse_xmp_number(coordinate.trim()).ok_or(())?;
            clamped |= !(0.0..=255.0).contains(&input);
            Ok((input.clamp(0.0, 255.0) / 255.0 * 10_000.0).round() / 10_000.0 + 0.0)
        };
        points.push([normalize(x)?, normalize(y)?]);
    }
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    points.dedup_by(|later, earlier| {
        if later[0] != earlier[0] {
            return false;
        }
        *earlier = *later;
        true
    });
    if points.len() < 2 {
        return Err(());
    }
    let identity = points.first() == Some(&[0.0, 0.0])
        && points.last() == Some(&[1.0, 1.0])
        && points.iter().all(|[x, y]| x == y);
    if identity && !clamped {
        return Ok(None);
    }
    if points.len() > MAX_POINTS {
        let knots: CurvePoints = points.iter().map(|&[x, y]| [x as f32, y as f32]).collect();
        // PCHIP evaluates the original knots before enforcing the stored curve's point limit.
        let curve = Pchip::new(&knots).ok_or(())?;
        let last = u32::try_from(MAX_POINTS - 1).map_err(|_| ())?;
        points = (0..=last)
            .map(|i| {
                let x = f64::from(i) / f64::from(last);
                [x, curve.eval(x).clamp(0.0, 1.0)]
            })
            .collect();
    }
    Ok(Some(Converted {
        value: if identity { Value::Null } else { json!(points) },
        clamped,
    }))
}
