//! Parameterized SQL filtering and sorting for `index.db` (SPEC-U02 REQ-U02-15, AC-U02-12).
//!
//! Every user value is bound as a SQLite parameter — no value is ever interpolated into SQL.

use rusqlite::types::Value;
use rusqlite::{Connection, Row, params_from_iter};
use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;

use super::index::{IndexError, LibraryIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ImageKind {
    Raw,
    Jpeg,
    Tiff,
    Png,
}

impl ImageKind {
    const fn as_db(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Jpeg => "jpeg",
            Self::Tiff => "tiff",
            Self::Png => "png",
        }
    }

    fn from_db(s: &str) -> Self {
        match s {
            "jpeg" => Self::Jpeg,
            "tiff" => Self::Tiff,
            "png" => Self::Png,
            _ => Self::Raw,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Flag {
    Pick,
    Reject,
}

impl Flag {
    const fn as_db(self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Reject => "reject",
        }
    }

    fn from_db(s: &str) -> Self {
        if s == "pick" {
            Self::Pick
        } else {
            Self::Reject
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ColorLabel {
    Red,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl ColorLabel {
    const fn as_db(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
        }
    }

    fn from_db(s: &str) -> Self {
        match s {
            "red" => Self::Red,
            "yellow" => Self::Yellow,
            "green" => Self::Green,
            "blue" => Self::Blue,
            _ => Self::Purple,
        }
    }
}

#[allow(clippy::option_option)]
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibFilter {
    pub min_rating: Option<u8>,
    pub exact_rating: Option<u8>,
    /// `Some(None)` = no flag.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[specta(type = Option<Flag>)]
    pub flag: Option<Option<Flag>>,
    pub labels: Option<Vec<ColorLabel>>,
    pub edited: Option<bool>,
    pub kinds: Option<Vec<ImageKind>>,
    pub iso_min: Option<u32>,
    pub iso_max: Option<u32>,
    pub camera: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    Name,
    CaptureTime,
    ModifiedTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibSort {
    pub by: SortBy,
    pub desc: bool,
}

/// One row returned by [`list_images`] / [`query_images`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRow {
    pub image_id: String,
    pub filename: String,
    pub kind: ImageKind,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub rating: u8,
    pub flag: Option<Flag>,
    pub label: Option<ColorLabel>,
    pub has_sidecar: bool,
    pub edited: bool,
    /// Unix milliseconds.
    pub capture_time: Option<i64>,
    pub capture_time_estimated: bool,
    pub camera: Option<String>,
    pub iso: Option<u32>,
    pub error_code: Option<String>,
}

const CAMERA_EXPR: &str = "CASE \
     WHEN make IS NOT NULL AND model IS NOT NULL THEN make || ' ' || model \
     ELSE COALESCE(model, make) \
     END";

const SELECT_COLUMNS: &str = "id, filename, kind, width, height, rating, flag, color_label, \
     has_sidecar, edited, capture_time, capture_time_estimated, \
     CASE WHEN make IS NOT NULL AND model IS NOT NULL THEN make || ' ' || model ELSE COALESCE(model, make) END, \
     iso, error_code";

fn map_row(r: &Row<'_>) -> rusqlite::Result<ImageRow> {
    let kind: String = r.get(2)?;
    let flag: Option<String> = r.get(6)?;
    let label: Option<String> = r.get(7)?;
    Ok(ImageRow {
        image_id: r.get(0)?,
        filename: r.get(1)?,
        kind: ImageKind::from_db(&kind),
        w: r.get(3)?,
        h: r.get(4)?,
        rating: r.get(5)?,
        flag: flag.as_deref().map(Flag::from_db),
        label: label.as_deref().map(ColorLabel::from_db),
        has_sidecar: r.get(8)?,
        edited: r.get(9)?,
        capture_time: r.get(10)?,
        capture_time_estimated: r.get(11)?,
        camera: r.get(12)?,
        iso: r.get(13)?,
        error_code: r.get(14)?,
    })
}

/// Builds a parameterized `WHERE` clause and bound values for `folder_id` + `filter`.
fn build_where(folder_id: &str, filter: &LibFilter) -> (String, Vec<Value>) {
    let mut clauses: Vec<String> = Vec::with_capacity(10);
    let mut params: Vec<Value> = Vec::with_capacity(16);

    clauses.push("folder_id = ?".to_owned());
    params.push(Value::Text(folder_id.to_owned()));

    if let Some(min_rating) = filter.min_rating {
        clauses.push("rating >= ?".to_owned());
        params.push(Value::Integer(i64::from(min_rating)));
    }
    if let Some(exact_rating) = filter.exact_rating {
        clauses.push("rating = ?".to_owned());
        params.push(Value::Integer(i64::from(exact_rating)));
    }
    if let Some(flag_filter) = filter.flag {
        match flag_filter {
            None => clauses.push("flag IS NULL".to_owned()),
            Some(flag) => {
                clauses.push("flag = ?".to_owned());
                params.push(Value::Text(flag.as_db().to_owned()));
            }
        }
    }
    if let Some(labels) = &filter.labels {
        if labels.is_empty() {
            clauses.push("1 = 0".to_owned());
        } else {
            let placeholders = vec!["?"; labels.len()].join(", ");
            clauses.push(format!("color_label IN ({placeholders})"));
            for &label in labels {
                params.push(Value::Text(label.as_db().to_owned()));
            }
        }
    }
    if let Some(edited) = filter.edited {
        clauses.push("edited = ?".to_owned());
        params.push(Value::Integer(i64::from(edited)));
    }
    if let Some(kinds) = &filter.kinds {
        if kinds.is_empty() {
            clauses.push("1 = 0".to_owned());
        } else {
            let placeholders = vec!["?"; kinds.len()].join(", ");
            clauses.push(format!("kind IN ({placeholders})"));
            for &kind in kinds {
                params.push(Value::Text(kind.as_db().to_owned()));
            }
        }
    }
    if let Some(iso_min) = filter.iso_min {
        clauses.push("iso >= ?".to_owned());
        params.push(Value::Integer(i64::from(iso_min)));
    }
    if let Some(iso_max) = filter.iso_max {
        clauses.push("iso <= ?".to_owned());
        params.push(Value::Integer(i64::from(iso_max)));
    }
    if let Some(camera) = &filter.camera {
        clauses.push(format!("{CAMERA_EXPR} = ?"));
        params.push(Value::Text(camera.clone()));
    }

    (clauses.join(" AND "), params)
}

const fn order_by(sort: LibSort) -> &'static str {
    match (sort.by, sort.desc) {
        (SortBy::Name, false) => "filename_nfc ASC, id ASC",
        (SortBy::Name, true) => "filename_nfc DESC, id DESC",
        (SortBy::CaptureTime, false) => {
            "COALESCE(capture_time, src_mtime) ASC, filename_nfc ASC, id ASC"
        }
        (SortBy::CaptureTime, true) => {
            "COALESCE(capture_time, src_mtime) DESC, filename_nfc DESC, id DESC"
        }
        (SortBy::ModifiedTime, false) => "src_mtime ASC, filename_nfc ASC, id ASC",
        (SortBy::ModifiedTime, true) => "src_mtime DESC, filename_nfc DESC, id DESC",
    }
}

/// Runs the parameterized filter + sort query and total count on `conn`.
///
/// # Errors
/// Returns any SQLite error from preparing or executing the query.
pub fn query_images(
    conn: &Connection,
    folder_id: &str,
    filter: &LibFilter,
    sort: LibSort,
    offset: u32,
    limit: u32,
) -> rusqlite::Result<(Vec<ImageRow>, u32)> {
    let (where_sql, mut params) = build_where(folder_id, filter);

    let count_sql = format!("SELECT count(*) FROM images WHERE {where_sql}");
    let total: u32 = conn.query_row(&count_sql, params_from_iter(params.iter()), |r| r.get(0))?;

    if total == 0 || limit == 0 {
        return Ok((Vec::new(), total));
    }

    let order_sql = order_by(sort);
    let select_sql = format!(
        "SELECT {SELECT_COLUMNS} FROM images WHERE {where_sql} ORDER BY {order_sql} LIMIT ? OFFSET ?"
    );
    params.push(Value::Integer(i64::from(limit)));
    params.push(Value::Integer(i64::from(offset)));

    let mut stmt = conn.prepare(&select_sql)?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), map_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok((rows, total))
}

/// Queries one filtered and sorted page from `index` together with the total matching count.
///
/// # Errors
/// Propagates [`IndexError`] from the underlying SQLite reader.
pub fn list_images(
    index: &LibraryIndex,
    folder_id: &str,
    filter: &LibFilter,
    sort: LibSort,
    offset: u32,
    limit: u32,
) -> Result<(Vec<ImageRow>, u32), IndexError> {
    let folder_id = folder_id.to_owned();
    let filter = filter.clone();
    index.read(move |conn| query_images(conn, &folder_id, &filter, sort, offset, limit))
}
