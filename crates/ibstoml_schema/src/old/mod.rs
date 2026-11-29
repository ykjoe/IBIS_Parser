//! Compatibility API based on `SectionSpec` trees.
//!
//! Existing public names are re-exported by the crate root for current consumers.
//! New schema and document-reading functionality belongs in [`crate::ibs_schema`]
//! and [`crate::ibstoml_parser`].
//!
//! Keep this module focused on preserving the existing compatibility surface. See
//! `docs/ibstoml_schema_guide.md` for module responsibilities and reading functions.
//!
//! Layout:
//!
//! | File | Content |
//! |------|---------|
//! | `spec.rs` | types (`Occurrence` / `SectionFormat` / `HeaderFormat` / `ParamType` / `FieldSpec` / `SectionSpec`), the value model (`ParsedValue` / `Corner` / `ParsedTable` / `ParsedField`), the fixed vocabularies and `naming` |
//! | `loader.rs` | `ibis_schema.toml` → cached `SectionSpec` tree (`cache` / `section` / `decode`) |
//! | `lookup.rs` | the query primitives (`load_schema` / `file_header_section` / `find_*`) |

pub(crate) mod loader;
pub(crate) mod lookup;
pub(crate) mod spec;

pub use loader::SCHEMA_SOURCE;
pub use lookup::{
    file_header_section, find_child, find_descendant, find_field, find_level, find_root,
    load_schema,
};
pub use spec::{
    is_metadata_key, keyword_level, normalize_keyword, to_snake_key, Corner, FieldSpec,
    HeaderFormat, Occurrence, ParamType, ParsedField, ParsedTable, ParsedValue, SectionFormat,
    SectionSpec, CORNER_NAMES, FILE_HEADER_CONTAINER, IV_COLUMN_NAMES, TERMINATOR_KEYWORD,
    UNMATCHED_LINES_KEY, VT_COLUMN_NAMES,
};
