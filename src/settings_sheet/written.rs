//! A value that the settings sheet writes into the config file, and its conversion to the
//! value of `toml_edit`. This module is in the pure core.

/// A value that the sheet writes into the config file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Written {
    Text(String),
    Integer(i64),
    Float(f64),
    Bool(bool),
    Words(Vec<String>),
}

impl From<Written> for toml_edit::Value {
    fn from(written: Written) -> toml_edit::Value {
        match written {
            Written::Text(text) => text.into(),
            Written::Integer(number) => number.into(),
            Written::Float(number) => number.into(),
            Written::Bool(on) => on.into(),
            Written::Words(words) => toml_edit::Value::Array(words.into_iter().collect()),
        }
    }
}
