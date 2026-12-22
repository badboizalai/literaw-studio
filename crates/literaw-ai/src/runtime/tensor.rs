//! Tensor types crossing the backend boundary.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DType {
    F32,
    F16,
    U8,
    I64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Nhwc,
    Nchw,
    Flat,
}

/// Model input or output as declared in the lock; `-1` in `shape` means dynamic.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TensorSpec {
    pub name: String,
    pub shape: Vec<i64>,
    pub dtype: DType,
    pub layout: Option<Layout>,
}

/// Borrowed input. Data is always f32 on the Rust side; the backend converts to f16.
#[derive(Debug, Clone, Copy)]
pub struct TensorView<'a> {
    pub name: &'a str,
    pub shape: &'a [i64],
    pub data: &'a [f32],
}

#[derive(Debug, Clone, PartialEq)]
pub struct TensorOwned {
    pub name: String,
    pub shape: Vec<i64>,
    pub data: Vec<f32>,
}
