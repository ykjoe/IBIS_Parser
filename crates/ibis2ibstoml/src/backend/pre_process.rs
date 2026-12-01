// =============================================================================
// pre_process — first phase: keyword marking and scope resolution
//
// This phase walks the frontend AST once, in pre-order, and annotates every node
// with what the schema says about its keyword:
//
//   - occurrence — `[X]` (single) versus `[[X]]` (multiple);
//   - resolved schema path — the declaration that `content_parse` reuses.
//
// Structural problems (keywords the schema does not know) are collected instead
// of aborting, so the lenient mode can still produce a parse.
// =============================================================================

//! First phase of the backend: keyword marking plus the shared scope resolver.
//!
//! The marks produced here are consumed by `content_parse` in the same pre-order,
//! which keeps keyword resolution in one place instead of repeating it per stage.

use crate::frontend::SectionNode;
use crate::schema::{
    KeywordSpec, Occurrence, PathGuessError, is_file_header_container, resolve_keyword,
    resolve_keyword_in_scope,
};

use super::{Diagnostic, ValidationCollector};

/// One keyword annotated by the preprocess phase.
#[derive(Debug, Clone)]
pub(crate) struct KeywordMark {
    pub(crate) keyword: String, // Canonical schema name; the raw keyword when unknown.
    pub(crate) occurrence: Occurrence, // Single (`[X]`) or multiple (`[[X]]`) inside its parent.
    pub(crate) spec: Option<KeywordSpec>, // Resolved schema path; `None` when unknown or ambiguous.
}

/// Marks every node of the AST with its schema occurrence and declaration.
///
/// # Parameters
///
/// * `tree` — Root-level sections produced by the frontend.
/// * `collector` — Sink for unknown and ambiguous keyword diagnostics.
///
/// # Returns
///
/// * `Vec<KeywordMark>` — Marks in pre-order, aligned with the AST traversal that
///   `content_parse` performs.
pub(crate) fn mark_keywords(
    tree: &[SectionNode],
    collector: &mut ValidationCollector,
) -> Vec<KeywordMark> {
    let mut marks: Vec<KeywordMark> = Vec::new();
    for node in tree {
        mark_node(node, None, "", &mut marks, collector);
    }
    marks
}

/// Resolves the schema spec of a keyword inside an optional parent scope.
///
/// The frontend flattens sections deeper than two levels, so resolution falls back
/// from direct child to any descendant and finally to the top-level sections.
///
/// Takes the `keyword` and the `parent_spec` (or `None` at the document root);
/// returns the matching spec when the schema knows the keyword.
pub(crate) fn resolve_spec(
    keyword: &str,
    parent_spec: Option<&KeywordSpec>,
) -> Option<KeywordSpec> {
    resolve_spec_result(keyword, parent_spec).ok()
}

fn resolve_spec_result(
    keyword: &str,
    parent_spec: Option<&KeywordSpec>,
) -> Result<KeywordSpec, PathGuessError> {
    if is_file_header_container(keyword) {
        return Ok(KeywordSpec::file_header());
    }

    if let Some(parent) = parent_spec {
        return resolve_keyword_in_scope(keyword, Some(parent));
    }

    resolve_keyword(keyword)
}

/// Marks one node and recurses into its children.
///
/// Takes the AST `node`, the `parent_spec` of its scope, the `parent_scope_path`,
/// the mark `accumulator` and the problem `collector`.
fn mark_node(
    node: &SectionNode,
    parent_spec: Option<&KeywordSpec>,
    parent_scope_path: &str,
    accumulator: &mut Vec<KeywordMark>,
    collector: &mut ValidationCollector,
) {
    let resolution = resolve_spec_result(&node.keyword, parent_spec);
    if let Err(PathGuessError::MultipleMatches { candidates }) = &resolution {
        let scope = if parent_scope_path.is_empty() {
            "(file)"
        } else {
            parent_scope_path
        };
        collector.report(Diagnostic::ambiguous_keyword(
            scope,
            &node.keyword,
            candidates,
        ));
    }
    let not_found = matches!(&resolution, Err(PathGuessError::NotFound));
    let spec = resolution.ok();
    let keyword = match &spec {
        Some(section) => section.name().to_string(),
        None => node.keyword.clone(),
    };
    let scope_path = if parent_scope_path.is_empty() {
        keyword.clone()
    } else {
        format!("{parent_scope_path}.{keyword}")
    };

    let occurrence = match &spec {
        Some(section) => section.occurrence(),
        None => Occurrence::Once,
    };

    if not_found {
        let scope = if parent_scope_path.is_empty() {
            "(file)"
        } else {
            parent_scope_path
        };
        collector.report(Diagnostic::unknown_keyword(scope, &node.keyword));
    }

    accumulator.push(KeywordMark {
        keyword,
        occurrence,
        spec: spec.clone(),
    });

    for child in &node.children {
        mark_node(child, spec.as_ref(), &scope_path, accumulator, collector);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Rule;
    use crate::frontend::NodeKind;

    /// Builds an AST node for tests.
    fn section(keyword: &str, content: Vec<&str>, children: Vec<SectionNode>) -> SectionNode {
        SectionNode {
            keyword: keyword.to_string(),
            kind: NodeKind::Regular,
            content: content.into_iter().map(str::to_string).collect(),
            children,
        }
    }

    #[test]
    fn test_component_children_are_marked_with_scope_paths() {
        let tree = vec![section(
            "Component",
            vec!["MyChip"],
            vec![
                section("Manufacturer", vec!["Acme"], vec![]),
                section(
                    "Pin",
                    vec!["signal_name model_name R_pin L_pin C_pin", "PA0 IO8TC"],
                    vec![],
                ),
            ],
        )];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert!(
            collector.errors.is_empty(),
            "unexpected: {:?}",
            collector.errors
        );
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[0].keyword, "Component");
        assert_eq!(marks[0].occurrence, Occurrence::Multiple);
        assert_eq!(marks[1].keyword, "Manufacturer");
        assert_eq!(marks[2].keyword, "Pin");
        assert_eq!(marks[2].occurrence, Occurrence::Once);
    }

    #[test]
    fn test_file_header_container_is_single_and_its_fields_are_known() {
        let tree = vec![section(
            "File_Header",
            vec![],
            vec![
                section("IBIS ver", vec!["2.1"], vec![]),
                section("Notes", vec!["note line"], vec![]),
            ],
        )];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert!(
            collector.errors.is_empty(),
            "unexpected: {:?}",
            collector.errors
        );
        assert_eq!(marks[0].keyword, "File_Header");
        assert_eq!(marks[0].occurrence, Occurrence::Once);
        assert_eq!(marks[1].keyword, "IBIS_Ver");
        assert_eq!(marks[2].keyword, "Notes");
    }

    #[test]
    fn test_third_level_section_is_found_through_descendant_lookup() {
        let tree = vec![section(
            "Define Package Model",
            vec!["PKG"],
            vec![
                section("Model Data", vec![], vec![]),
                section("Resistance Matrix", vec!["1 2", "0.1 0.2"], vec![]),
            ],
        )];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert!(
            collector.errors.is_empty(),
            "unexpected: {:?}",
            collector.errors
        );
        assert_eq!(marks[2].keyword, "Resistance_Matrix");
        assert_eq!(marks[2].keyword, "Resistance_Matrix");
    }

    #[test]
    fn test_unknown_keyword_is_collected() {
        let tree = vec![section("Mystery Section", vec!["x"], vec![])];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert_eq!(marks.len(), 1);
        assert!(marks[0].spec.is_none());

        let first_error = collector
            .errors
            .first()
            .expect("an unknown-keyword finding");
        assert_eq!(first_error.rule, Rule::UnknownKeyword);
        assert!(first_error.message.contains("Mystery Section"));
    }

    #[test]
    fn test_ambiguous_keyword_is_reported_with_candidates() {
        let tree = vec![section("Pulldown", vec!["0 0"], vec![])];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert!(marks[0].spec.is_none());
        let finding = collector
            .errors
            .first()
            .expect("an ambiguous-keyword finding");
        assert_eq!(collector.errors.len(), 1);
        assert_eq!(finding.rule, Rule::AmbiguousKeyword);
        assert!(finding.message.contains("Model.Pulldown"));
        assert!(finding.message.contains("Submodel.Pulldown"));
    }

    #[test]
    fn test_keyword_from_an_unrelated_scope_is_unknown() {
        let tree = vec![section(
            "Model",
            vec!["MODEL"],
            vec![section("Manufacturer", vec!["Acme"], vec![])],
        )];
        let mut collector = ValidationCollector::new();
        let marks = mark_keywords(&tree, &mut collector);

        assert!(marks[1].spec.is_none());
        assert_eq!(collector.errors.len(), 1);
        assert_eq!(collector.errors[0].rule, Rule::UnknownKeyword);
    }
}
