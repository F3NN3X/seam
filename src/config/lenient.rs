//! Reading a file that doesn't parse whole: every value this build can read is kept, and only the
//! ones it can't are dropped, so one setting from a newer or older Seam never costs the whole config.

use super::*;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// What the bytes of a config came to.
pub(crate) struct Parsed {
    pub config: Config,
    /// The file as JSON, as it was before anything was dropped or moved forward.
    pub value: Value,
    /// Each value dropped, with the error that dropped it. Empty when the file parsed whole.
    pub dropped: Vec<String>,
    /// The file didn't parse whole, whether or not anything had to be dropped.
    pub partly: bool,
}

/// One step into the file: a key of an object, or an entry of a list.
enum Step<'a> {
    Key(&'a str),
    Entry(usize),
}

/// The bytes as a config: whole if they parse, else every part that does. An error only for bytes
/// that aren't JSON, or JSON that isn't an object, where there is nothing to keep.
pub(crate) fn parse(bytes: &[u8]) -> Result<Parsed, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    from_value(value)
}

/// `parse` for a file already read as JSON.
pub(crate) fn from_value(value: Value) -> Result<Parsed, String> {
    if !value.is_object() {
        return Err("the file isn't a JSON object".to_string());
    }
    let whole = match Config::deserialize(&value) {
        Ok(config) => return Ok(Parsed { config, value, dropped: Vec::new(), partly: false }),
        Err(e) => e.to_string(),
    };
    let mut dropped = Vec::new();
    let kept = keep::<Config>(&mut Vec::new(), &value, &mut dropped);
    let config = kept.and_then(|kept| Config::deserialize(&kept).ok()).ok_or(whole)?;
    Ok(Parsed { config, value, dropped, partly: true })
}

/// What a `T` at `at` takes of `value`: all of it, or each field and entry that parses on its own
/// (recursing into the ones that don't), or nothing. A part is tested in place, as the only thing in
/// a `T`, so every default around it is the type's own. A part whose parts parse but that doesn't
/// parse put back together, such as a border missing a field, goes whole.
fn keep<'a, T: DeserializeOwned>(at: &mut Vec<Step<'a>>, value: &'a Value, dropped: &mut Vec<String>) -> Option<Value> {
    let error = match test::<T>(at, value) {
        Ok(()) => return Some(value.clone()),
        Err(e) => e,
    };
    let mut inner = Vec::new();
    let parts = match value {
        Value::Object(fields) => {
            let mut kept = Map::new();
            for (key, field) in fields {
                at.push(Step::Key(key));
                if let Some(field) = keep::<T>(at, field, &mut inner) {
                    kept.insert(key.clone(), field);
                }
                at.pop();
            }
            Some(Value::Object(kept))
        }
        Value::Array(entries) => {
            let mut kept = Vec::new();
            for (i, entry) in entries.iter().enumerate() {
                at.push(Step::Entry(i));
                kept.extend(keep::<T>(at, entry, &mut inner));
                at.pop();
            }
            Some(Value::Array(kept))
        }
        _ => None,
    };
    match parts.filter(|parts| test::<T>(at, parts).is_ok()) {
        Some(parts) => {
            dropped.extend(inner);
            Some(parts)
        }
        None => {
            dropped.push(format!("{}: {error}", shown(at)));
            None
        }
    }
}

/// Whether `value` parses as the only thing at `at` in a `T`.
fn test<T: DeserializeOwned>(at: &[Step<'_>], value: &Value) -> Result<(), serde_json::Error> {
    let mut nested = value.clone();
    for step in at.iter().rev() {
        nested = match step {
            Step::Key(key) => Value::Object(Map::from_iter([(key.to_string(), nested)])),
            Step::Entry(_) => Value::Array(vec![nested]),
        };
    }
    T::deserialize(&nested).map(|_| ())
}

/// `desks.a|b.borders[0]`, for the log.
fn shown(at: &[Step<'_>]) -> String {
    let mut path = String::new();
    for step in at {
        match step {
            Step::Key(key) if path.is_empty() => path.push_str(key),
            Step::Key(key) => path.push_str(&format!(".{key}")),
            Step::Entry(i) => path.push_str(&format!("[{i}]")),
        }
    }
    if path.is_empty() { "the file".to_string() } else { path }
}
