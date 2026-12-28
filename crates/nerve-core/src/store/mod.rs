//! SQL of the engine's tables, copied from the TypeScript repositories. Functions take the
//! job's connection; a job's writes are one transaction ([`crate::unit`]).

pub mod assets;
pub mod async_bash;
pub mod conversations;
pub mod events;
pub mod inputs;
pub mod projects;
pub mod references;
pub mod tool_calls;

use crate::error::{Error, Result};
use nerve_storage::db::rusqlite::{self, Row, types::Type};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// A stored JSON column. Lone surrogates, which JavaScript could write, are replaced.
pub(crate) fn json_column(row: &Row<'_>, name: &str) -> rusqlite::Result<Value> {
    let text: String = row.get(name)?;
    parse_json(&text)
}

fn parse_json(text: &str) -> rusqlite::Result<Value> {
    nerve_compat::json::parse(text)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error)))
}

pub(crate) fn optional_json_column(row: &Row<'_>, name: &str) -> rusqlite::Result<Option<Value>> {
    if row.get_ref(name)? == rusqlite::types::ValueRef::Null {
        return Ok(None);
    }
    json_column(row, name).map(Some)
}

/// Checks a row against its contract type.
pub(crate) fn decode<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|error| Error::internal(error.to_string()))
}

/// A string enum as its column text.
pub(crate) fn text_of<T: Serialize>(value: &T) -> Result<String> {
    match serde_json::to_value(value)? {
        Value::String(text) => Ok(text),
        other => Err(Error::internal(format!("not a text value: {other}"))),
    }
}

pub(crate) fn stringify<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    Ok(nerve_compat::json::stringify(value)?)
}

/// `query_map` into a vector.
pub(crate) fn rows<T>(
    connection: &rusqlite::Connection,
    sql: &str,
    params: impl rusqlite::Params,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = connection.prepare_cached(sql)?;
    let found = statement
        .query_map(params, map)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}
