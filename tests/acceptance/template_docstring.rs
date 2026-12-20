//! `@docstring(<name>)` (#369): a template takes the caller's doc string as a
//! variable, and every mismatch is exit 2 before the first request.

use super::templates::{CONFIG, bddkit, project};

const PRODUCT: &str = r#"Feature: product
  @docstring(payload)
  Scenario: I create a product with:
    Given set variable "copy" to "<<payload>>"
    Then variable "payload" should be equal to "sku=A-1"
    And variable "copy" should be equal to "sku=A-1"
"#;

const CALLER: &str = r#"Feature: orders
  Scenario: s
    Given set variable "sku" to "A-1"
    When I create a product with:
      """
      sku=<<sku>>
      """
"#;

fn run_pair(name: &str, template: &str, caller: &str) -> (Option<i32>, String) {
    let dir = project(
        name,
        CONFIG,
        &[
            ("steps/product.feature", template),
            ("features/orders.feature", caller),
        ],
    );
    bddkit(&["run"], &dir)
}

#[test]
fn the_callers_doc_string_is_interpolated_in_the_callers_scope_and_bound_to_the_name() {
    let (code, text) = run_pair("pass", PRODUCT, CALLER);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_doc_string_for_a_template_without_the_tag_is_exit_2() {
    let plain = "Feature: product\n  Scenario: I create a product with:\n    Given set variable \"x\" to \"1\"\n";
    let (code, text) = run_pair("no-tag", plain, CALLER);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("takes no doc string"), "{text}");
}

#[test]
fn a_call_without_a_doc_string_to_a_template_with_the_tag_is_exit_2() {
    let call = "Feature: orders\n  Scenario: s\n    When I create a product with:\n";
    let (code, text) = run_pair("no-doc", PRODUCT, call);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("needs a doc string"), "{text}");
}

#[test]
fn a_table_at_a_template_call_is_exit_2() {
    let call = "Feature: orders\n  Scenario: s\n    When I create a product with:\n      | a |\n      | 1 |\n";
    let (code, text) = run_pair("table", PRODUCT, call);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("a template call does not take a table"),
        "{text}"
    );
}

#[test]
fn a_docstring_name_equal_to_a_parameter_is_exit_2() {
    let template = "Feature: p\n  @docstring(x)\n  Scenario: I send {x:text}\n    Given set variable \"a\" to \"1\"\n";
    let (code, text) = run_pair("clash", template, SHOW_CALL);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("also a parameter"), "{text}");
}

const SHOW_CALL: &str = "Feature: f\n  Scenario: s\n    Given Show all variables\n";

const STANDALONE: &str = r#"Feature: product
  @docstring(payload)
  Scenario Outline: I create a product named {name:text} with:
    Then variable "payload" should be equal to "<<name>>-body"

    Examples:
      | name | payload |
      | one  | one-body |
"#;

#[test]
fn a_standalone_run_takes_the_value_from_the_examples_column() {
    let dir = project(
        "alone",
        CONFIG,
        &[
            ("steps/product.feature", STANDALONE),
            ("features/t.feature", SHOW_CALL),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/product.feature"], &dir);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_standalone_run_without_the_column_is_exit_2_with_the_reason() {
    let without = STANDALONE
        .replace("| name | payload |", "| name |")
        .replace("| one  | one-body |", "| one  |");
    let dir = project(
        "alone-missing",
        CONFIG,
        &[
            ("steps/product.feature", &without),
            ("features/t.feature", SHOW_CALL),
        ],
    );
    let (code, text) = bddkit(&["run", "steps/product.feature"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no column for <payload>"), "{text}");
}

#[test]
fn a_macro_body_cannot_call_a_template_that_takes_a_doc_string() {
    let dir = project(
        "macro-body",
        "paths: [features]\ntemplates: [steps]\nmacro_paths: [macros]\nresources:\n  api: {}\n",
        &[
            ("steps/product.feature", PRODUCT),
            (
                "macros/m.yaml",
                "- step: I seed the shop\n  do: [\"I create a product with:\"]\n",
            ),
            (
                "features/orders.feature",
                "Feature: orders\n  Scenario: s\n    When I seed the shop\n",
            ),
        ],
    );
    let (code, text) = bddkit(&["run"], &dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("needs a doc string"), "{text}");
}
