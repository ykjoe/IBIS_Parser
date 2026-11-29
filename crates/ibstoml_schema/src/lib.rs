//! The shared IBIS 7.0 structural specification (`ibstoml_schema`).
//!
//! This crate answers two kinds of question, and keeps them apart:
//!
//! | Kind | Question | Module | Source |
//! |------|----------|--------|--------|
//! | Settings | What is a keyword / parameter *supposed* to be? | [`ibs_schema`] | `ibis_schema.toml`, embedded at compile time |
//! | Information | What does *this* `.ibs.toml` contain? | [`ibstoml_parser`] | a `toml::Table` read from the file |
//!
//! Neither side builds a model: `ibis_schema.toml` is parsed once into a
//! [`toml::Table`] and every query is a path walk over that table, while a document is
//! simply read into another table and read in place. The only cross dependency is
//! [`ibstoml_parser::typed`], which asks [`ibs_schema::ty`] for the declared type.
//!
//! # Examples
//!
//! ```rust
//! use ibstoml_schema::ibs_schema::{
//!     embedded_schema, IbisKeywordFormat, IbisKwHeadFormat, IbisKwParamFormat,
//! };
//! use ibstoml_schema::ibstoml_parser;
//!
//! // Settings: what `[Component Pin]` looks like.
//! let settings = embedded_schema();
//! assert_eq!(settings.keyword_format("Component.Pin"), Some(IbisKeywordFormat::Table));
//! assert_eq!(settings.header_format("Component.Pin"), Some(IbisKwHeadFormat::TableHeader));
//! assert_eq!(settings.param_format("Component.Pin", "R_pin"), Some(IbisKwParamFormat::Quantity));
//! assert_eq!(
//!     settings.param_names("Component.Pin"),
//!     Some(vec!["col0", "signal_name", "model_name", "R_pin", "L_pin", "C_pin"])
//! );
//!
//! // Information: what one document contains.
//! let document = ibstoml_parser::from_text(
//!     "[Component.Pin]\npin = { header = [\"col0\"], data = [[\"1\"]] }\n",
//! )
//! .expect("valid TOML");
//! assert!(ibstoml_parser::at(&document, "Component.Pin.pin").is_some());
//! ```
//!
//! # The `old` module
//!
//! [`old`] exposes the `SectionSpec`-based compatibility API (`find_root` / `find_child` /
//! `find_level` / `find_field` / `load_schema` / `SectionSpec` / the format enums). These
//! names remain re-exported at the crate root for existing consumers. New code should
//! use [`ibs_schema`] or [`ibstoml_parser`]. See `docs/ibstoml_schema_guide.md`.

mod old;

// The archived modules still address their siblings as `crate::spec` / `crate::loader`;
// these aliases keep those paths valid without touching the archived code.
pub(crate) use old::{loader, spec};

pub use old::*;

pub mod ibs_schema;
pub mod ibstoml_parser;

pub use ibstoml_parser::ParamValue;
