//! The shared IBIS 7.0 structural specification (`ibstoml_schema`).
//!
//! This crate answers two kinds of question, and keeps them apart:
//!
//! | Kind | Question | Module | Source |
//! |------|----------|--------|--------|
//! | Settings | What is a keyword / parameter *supposed* to be? | [`ibs_schema`] | `ibis_schema.toml`, embedded at compile time |
//! | Information | What does *this* `.ibs.toml` contain? | [`ibstoml_parser`] | a `toml::Table` read from the file |
//!
//! Neither side builds a parallel schema model: `ibis_schema.toml` is parsed once
//! into a [`toml::Table`] and queried through exact values or ranked path guesses,
//! while a document is read into another table and read in place.
//!
//! # Examples
//!
//! ```rust
//! use ibstoml_schema::ibs_schema::embedded_schema;
//! use ibstoml_schema::ibstoml_parser;
//!
//! // Settings: declarations for `Component.Pin`.
//! let settings = embedded_schema();
//! let keyword = settings.keyword("Component.Pin").expect("one matching keyword");
//! assert_eq!(
//!     settings.value(&format!("{keyword}.__schema__.format")).and_then(toml::Value::as_str),
//!     Some("table")
//! );
//! let parameter = settings.param("Component.Pin.R_pin").expect("one matching parameter");
//! assert_eq!(settings.value(&parameter).and_then(toml::Value::as_str), Some("quantity"));
//!
//! // Information: what one document contains.
//! let document = ibstoml_parser::from_text(
//!     "[Component.Pin]\npin = { header = [\"col0\"], data = [[\"1\"]] }\n",
//! )
//! .expect("valid TOML");
//! assert!(ibstoml_parser::at(&document, "Component.Pin.pin").is_some());
//! ```
//!
pub mod ibs_schema;
pub mod ibstoml_parser;

pub use ibstoml_parser::ParamValue;
