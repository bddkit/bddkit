use super::*;

const ASSERTION: StepKind = StepKind::Assertion {
    source: OptionsSource::Global,
    negative: false,
};

fn reg() -> Registry {
    Registry::new().unwrap()
}

#[test]
fn a_malformed_slot_in_a_typed_position_matches_no_step() {
    let r = reg();
    for text in ["I sleep <<x>> seconds", r#"I sleep "<<x>>" seconds"#] {
        assert!(r.find(text).unwrap().is_some(), "{text}");
    }
    for text in [
        "I sleep <<user-id>> seconds",
        "I sleep <<>> seconds",
        "I sleep <<1x>> seconds",
    ] {
        assert!(r.find(text).unwrap().is_none(), "{text}");
    }
}

#[test]
fn all_builtin_expressions_compile() {
    assert_eq!(COMPILED_BUILTINS.len(), BUILTIN_STEPS.len());
    assert!(Registry::new().is_ok());
}

#[test]
fn no_two_distinct_builtin_steps_conflict() {
    // The include twins share a StepId: one step, declared twice.
    for (i, (a, ca)) in BUILTIN_STEPS
        .iter()
        .zip(COMPILED_BUILTINS.iter())
        .enumerate()
    {
        for (b, cb) in BUILTIN_STEPS
            .iter()
            .zip(COMPILED_BUILTINS.iter())
            .skip(i + 1)
        {
            if a.id != b.id {
                assert!(
                    !expression::conflicts(&ca.variants, &cb.variants),
                    "{:?} conflicts with {:?}",
                    a.expression,
                    b.expression
                );
            }
        }
    }
}

#[test]
fn a_typed_position_accepts_a_whole_placeholder() {
    let reg = reg();
    let (target, caps, params) = reg
        .find_with_params("I sleep <<n>> seconds")
        .unwrap()
        .expect("matches");
    assert_eq!(target, StepId::Sleep);
    assert_eq!(caps, ["<<n>>"]);
    assert_eq!(params[0].name, "seconds");
    assert!(params[0].check("abc").is_err());
    assert!(reg.find(r#"I sleep "<<n>>" seconds"#).unwrap().is_some());
    assert!(reg.find("I sleep abc seconds").unwrap().is_none());
}

#[test]
fn a_plugin_step_carries_no_parameter_types() {
    let mut reg = Registry::new().expect("registry");
    reg.add_plugin_step(
        0,
        1,
        r#"^I upload file "([^"]*)"$"#,
        StepKind::Action,
        false,
        &[],
    )
    .expect("valid pattern");
    let (_, _, params) = reg
        .find_with_params(r#"I upload file "a""#)
        .unwrap()
        .expect("matches");
    assert!(params.is_empty());
}

fn expression_registry(expressions: &[&str]) -> Result<Registry, String> {
    let steps: Vec<_> = expressions
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let compiled = expression::compile(text, "text").expect("compiles");
            (
                0,
                index,
                crate::plugin::Declared::Expression(compiled),
                StepKind::Action,
                false,
            )
        })
        .collect();
    Registry::with_macros_and_plugins(MacroCatalog::default(), &steps, &[], None)
}

#[test]
fn a_plugin_expression_is_found_with_one_argument_per_parameter() {
    let reg = expression_registry(&[r#"I ship {n:uint} to "{city}""#]).expect("builds");
    for text in [r#"I ship 5 to "Riga""#, r#"I ship "5" to "Riga""#] {
        let (target, caps) = reg.find(text).expect("no ambiguity").expect("matched");
        assert!(matches!(target, StepTarget::Plugin { step: 0, .. }));
        assert_eq!(caps, ["5", "Riga"], "{text}");
    }
    assert!(
        reg.unknown_step_detail(r#"I ship abc to "Riga""#)
            .contains(r#"parameter <n> expects uint, got "abc""#)
    );
}

#[test]
fn a_plugin_expression_conflict_is_refused_as_a_macros_is() {
    let error =
        expression_registry(&[r#"set variable "{a}" to "{b}""#]).expect_err("overlaps a builtin");
    assert!(error.contains("conflicts with builtin step"), "{error}");
    let error = expression_registry(&["I ship {n:uint}", "I ship {n:word}"])
        .expect_err("overlaps the other plugin step");
    assert!(error.contains("conflicts with plugin step"), "{error}");
    expression_registry(&["I ship {n:uint}", "I ship all"]).expect("no overlap");
}

#[test]
fn a_plugin_secret_group_is_hidden_like_a_secret_parameter() {
    let mut reg = Registry::new().expect("registry");
    reg.add_plugin_step(
        0,
        1,
        r#"^I sign in as "([^"]*)" with "([^"]*)"$"#,
        StepKind::Action,
        false,
        &[2],
    )
    .expect("valid pattern");
    let redactor = crate::privacy::Redactor::new(
        &crate::privacy::Privacy::default(),
        crate::privacy::Secrets::new(7),
    );
    let shown = |text: &str| reg.display_text(text, &redactor).into_owned();
    assert_eq!(
        shown(r#"I sign in as "ann" with "hunter2""#),
        r#"I sign in as "ann" with "***""#
    );
    assert_eq!(
        shown(r#"I sign in as "ann" with "<<pw>>""#),
        r#"I sign in as "ann" with "<<pw>>""#
    );
    let (_, _, params) = reg
        .find_with_params(r#"I sign in as "ann" with "x""#)
        .unwrap()
        .expect("matches");
    assert_eq!(
        params.iter().map(|p| p.ty.secret).collect::<Vec<_>>(),
        [false, true]
    );
}

#[test]
fn nested_plugin_secret_groups_are_masked_once_and_do_not_panic() {
    let mut reg = Registry::new().expect("registry");
    reg.add_plugin_step(
        0,
        1,
        r#"^I use "((\w+):(\w+))"$"#,
        StepKind::Action,
        false,
        &[1, 2],
    )
    .expect("valid pattern");
    let redactor = crate::privacy::Redactor::new(
        &crate::privacy::Privacy::default(),
        crate::privacy::Secrets::new(7),
    );
    assert_eq!(
        reg.display_text(r#"I use "ann:pw""#, &redactor),
        r#"I use "***""#
    );
}

#[test]
fn a_plugin_step_is_found_like_any_other() {
    let mut reg = Registry::new().expect("registry");
    reg.add_plugin_step(
        0,
        1,
        r#"^I upload file "([^"]*)" to "([^"]*)"$"#,
        StepKind::Action,
        false,
        &[],
    )
    .expect("valid pattern");
    let (target, caps) = reg
        .find(r#"I upload file "report.pdf" to "backups""#)
        .expect("no ambiguity")
        .expect("matched");
    assert_eq!(
        target,
        StepTarget::Plugin {
            lib: 0,
            step: 1,
            kind: StepKind::Action,
            utility: false
        }
    );
    assert_eq!(caps, vec!["report.pdf".to_string(), "backups".to_string()]);
}

#[test]
fn an_invalid_plugin_pattern_is_rejected_at_registration() {
    let mut reg = Registry::new().expect("registry");
    let error = reg
        .add_plugin_step(
            0,
            0,
            "^I upload file \"([^\"]*$",
            StepKind::Action,
            false,
            &[],
        )
        .expect_err("unbalanced group");
    assert!(error.contains("plugin"), "{error}");
}

#[test]
fn a_plugin_pattern_colliding_with_a_builtin_is_an_ambiguity_error() {
    // Cross-layer ambiguity needs no separate checker: `find` already reports
    // every match, and validate::check runs `find` over every selected step
    // before the first request.
    let mut reg = Registry::new().expect("registry");
    reg.add_plugin_step(0, 0, r"^I sleep (\d+) seconds$", ASSERTION, false, &[])
        .expect("valid pattern");
    let error = reg
        .find("I sleep 2 seconds")
        .expect_err("two definitions match");
    assert!(error.contains("several definitions"), "{error}");
}

#[test]
fn a_group_name_with_regex_metacharacters_is_escaped_not_interpreted() {
    let reg = Registry::with_macros_and_plugins(
        MacroCatalog::default(),
        &[],
        &["widget.beta".to_string()],
        None,
    )
    .expect("registry");

    // If the dot were left as a regex metachar it would match any single
    // character here too, not just a literal dot.
    assert!(
        reg.find(r#"I use "x" widgetXbeta"#)
            .expect("no ambiguity")
            .is_none(),
        "an unescaped '.' would wrongly match any character"
    );
    assert!(
        reg.find(r#"I use "x" widget.beta"#)
            .expect("no ambiguity")
            .is_some(),
        "the literal group name must still match"
    );
}

#[test]
fn every_builtin_declares_a_known_group_and_a_description() {
    // The group is what `bddkit steps list` prints and filters on: a typo
    // there hides a whole step from discovery without failing anything else.
    const GROUPS: &[&str] = &["vars", "debug", "general"];
    for def in BUILTIN_STEPS {
        assert!(
            GROUPS.contains(&def.group),
            "{:?}: unknown group {:?}",
            def.id,
            def.group
        );
        assert!(
            !def.description.is_empty(),
            "{:?} has no description",
            def.id
        );
    }
}

#[test]
fn a_macro_conflicting_with_a_named_builtin_is_still_rejected() {
    // A parameterless macro against a builtin whose capture must expand:
    // the builtin side of the conflict check is the one under test.
    let path = std::env::temp_dir().join(format!(
        "bddkit-steps-named-group-conflict-{}.yaml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "- step: variable \"a\" should be empty\n  do: [Show all variables]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let error = Registry::with_macros(catalog).expect_err("the macro shadows a builtin");
    assert!(error.contains("conflicts with builtin"), "{error}");
}

#[test]
fn a_macro_conflicting_with_include_is_still_rejected() {
    // Regression (#50): the include steps end in an optional "( with:)";
    // a macro equal to the bare step must still be seen as shadowing it.
    let path = std::env::temp_dir().join(format!(
        "bddkit-steps-include-conflict-{}.yaml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "- step: I include \"setup.feature\"\n  do: [Show all variables]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let error = Registry::with_macros(catalog).expect_err("the macro shadows the Include builtin");
    assert!(error.contains("conflicts with builtin"), "{error}");

    std::fs::write(
        &path,
        "- step: \"I include \\\"setup.feature\\\" with:\"\n  do: [Show all variables]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let error = Registry::with_macros(catalog)
        .expect_err("the macro shadows the Include builtin with a table");
    assert!(error.contains("conflicts with builtin"), "{error}");
}

#[test]
fn a_macro_body_may_call_a_plugin_step() {
    // Macros exist to compose steps and plugins exist to add steps.
    // Validating macros before the plugin patterns are registered made a
    // plugin step in a macro body indistinguishable from a typo.
    let path = std::env::temp_dir().join(format!(
        "bddkit-steps-macro-calls-plugin-{}.yaml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "- step: I do the plugin thing\n  do: [I upload file \"a\" to \"b\"]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let reg = Registry::with_macros_and_plugins(
        catalog,
        &[(
            0,
            1,
            crate::plugin::Declared::Pattern {
                text: r#"^I upload file "([^"]*)" to "([^"]*)"$"#.to_string(),
                secret_groups: Vec::new(),
            },
            StepKind::Action,
            false,
        )],
        &[],
        None,
    )
    .expect("a plugin step in a macro body is not a typo");

    let (target, _) = reg
        .find("I do the plugin thing")
        .expect("no ambiguity")
        .expect("matched");
    assert_eq!(target, StepTarget::Macro(0));
}

#[test]
fn an_unknown_step_names_the_typed_parameter_that_refused_its_literal() {
    let reg = Registry::new().unwrap();
    assert_eq!(
        reg.unknown_step_detail("I sleep abc seconds"),
        "\n  parameter <seconds> expects uint, got \"abc\""
    );
    assert_eq!(
        reg.unknown_step_detail(r#"I sleep "abc" seconds"#),
        "\n  parameter <seconds> expects uint, got \"abc\""
    );
}

#[test]
fn an_unknown_step_suggests_the_closest_templates() {
    let reg = Registry::new().unwrap();
    let cases = [(
        r#"variable "a" should be empt"#,
        r#"variable "<name>" should be empty"#,
    )];
    for (text, suggestion) in cases {
        assert_eq!(
            reg.unknown_step_detail(text),
            format!("\n  did you mean: {suggestion}"),
            "{text}"
        );
    }
    assert_eq!(reg.unknown_step_detail("please make me a sandwich"), "");
    // Too far from every template at a third of the phrase: no guess.
    assert_eq!(
        reg.unknown_step_detail(r#"I send a GET request to "/x""#),
        ""
    );
    // An unterminated quote swallows the rest as one token, not drops it.
    let mut grouped = Registry::new().unwrap();
    grouped.add_use_group_step(&["echo".to_string()]).unwrap();
    assert_eq!(
        grouped.unknown_step_detail(r#"I use "x" ech"#),
        "\n  did you mean: I use \"<name>\" <group>"
    );
}

#[test]
fn tied_plugin_templates_are_all_suggested() {
    let mut reg = Registry::new().unwrap();
    reg.add_plugin_step(0, 0, r"^the echo counter is (\d+)$", ASSERTION, false, &[])
        .unwrap();
    reg.add_plugin_step(0, 1, r"^the echo counter was (\d+)$", ASSERTION, false, &[])
        .unwrap();
    assert_eq!(
        reg.unknown_step_detail("the echo counter be 3"),
        "\n  did you mean: the echo counter is <value1> or the echo counter was <value1>"
    );
}

#[test]
fn a_macro_body_with_a_near_miss_step_gets_a_suggestion() {
    let path = std::env::temp_dir().join(format!(
        "bddkit-steps-macro-near-miss-{}.yaml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "- step: I do the mystery thing\n  do: [Show all variable]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let error = Registry::with_macros_and_plugins(catalog, &[], &[], None)
        .expect_err("no step matches the body");
    assert!(
        error.contains("did you mean: Show all variables"),
        "{error}"
    );
}

#[test]
fn a_macro_body_calling_a_truly_unknown_step_still_fails() {
    let path = std::env::temp_dir().join(format!(
        "bddkit-steps-macro-calls-unknown-{}.yaml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        "- step: I do the mystery thing\n  do: [I have never heard of this step]\n",
    )
    .expect("write macro file");
    let catalog = MacroCatalog::load(std::slice::from_ref(&path)).expect("macro loads");
    std::fs::remove_file(&path).ok();

    let error = Registry::with_macros_and_plugins(catalog, &[], &[], None)
        .expect_err("no builtin, macro, or plugin step matches");
    assert!(error.contains("unknown step"), "{error}");
}

#[test]
fn eventual_modifiers_are_registered_as_actions() {
    let cases = [
        (
            "I expect the next assertion to pass eventually",
            StepId::ExpectEventually,
            vec![],
        ),
        (
            r#"I expect the next assertion to pass within "10" seconds"#,
            StepId::ExpectWithin,
            vec!["10".to_string()],
        ),
        (
            r#"I expect the next assertion to pass within "10" seconds, checking every "100" milliseconds"#,
            StepId::ExpectWithinEvery,
            vec!["10".to_string(), "100".to_string()],
        ),
        (
            r#"I expect the next assertion to hold for "10" seconds"#,
            StepId::ExpectHold,
            vec!["10".to_string()],
        ),
        (
            r#"I expect the next assertion to hold for "10" seconds, checking every "100" milliseconds"#,
            StepId::ExpectHoldEvery,
            vec!["10".to_string(), "100".to_string()],
        ),
    ];

    for (text, expected_id, expected_caps) in cases {
        let (target, caps) = reg().find(text).unwrap().expect("step is registered");
        let StepTarget::Builtin { id, kind } = target else {
            panic!("modifier resolved to a macro");
        };
        assert_eq!(id, expected_id);
        assert_eq!(kind, StepKind::Action);
        assert_eq!(caps, expected_caps);
    }
}

#[test]
fn assertions_keep_their_option_source_in_registry_metadata() {
    let cases = [(
        r#"variable "state" should be equal to "ready""#,
        OptionsSource::Global,
    )];

    for (text, source) in cases {
        let (target, _) = reg().find(text).unwrap().expect("assertion is registered");
        let StepTarget::Builtin { kind, .. } = target else {
            panic!("assertion resolved to a macro");
        };
        let negative = false;
        assert_eq!(kind, StepKind::Assertion { source, negative });
    }
}

#[test]
fn no_two_builtin_steps_are_ambiguous() {
    // Every pattern is checked against all the others on concrete examples.
    let samples = [
        r#"set variable "a" to "1""#,
        r#"set variable "a" to "1" global"#,
        r#"variable "a" should be equal to "1""#,
        r#"variable "a" should not be equal to "1""#,
        r#"variable "a" should contain "1""#,
        r#"variable "a" should not contain "1""#,
        r#"variable "a" should match "^\d+$""#,
        r#"variable "a" should not match "^\d+$""#,
        r#"variable "a" should be empty"#,
        "variable \"a\" should contain JSON:",
        "variable \"a\" should equal JSON:",
        "variable \"a\" should not contain JSON:",
        r#"the JSON node "a.b" of variable "c" should have 1 elements"#,
        r#"the JSON node "a.b" of variable "c" should have at least 1 elements"#,
        r#"the JSON node "a.b" of variable "c" should have at most 1 elements"#,
        r#"extract "id" from variable "a" as JSON as "b""#,
        r#"extract "id" from variable "a" as JSON as "b" global"#,
        r#"extract "(\d+)" from variable "a" as "b""#,
        r#"extract "(\d+)" from variable "a" as "b" global"#,
        r#"I encrypt "555555" with AES using key "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f" as "otp""#,
        "I am in debug mode",
        "I am not in debug mode",
        "I am collecting evidence",
        "I am not collecting evidence",
        r#"I sleep "5" seconds"#,
        "Show all variables",
        r#"Show "userId" variable"#,
        r#"I include "a.feature""#,
        r#"I include "a.feature" with:"#,
        r#"I include "a.feature" with prefix "p""#,
        r#"I include "a.feature" scenario "s" with prefix "p" with:"#,
    ];
    let r = reg();
    for s in samples {
        match r.find(s) {
            Ok(Some(_)) => {}
            Ok(None) => panic!("step not recognized: {s}"),
            Err(e) => panic!("ambiguity: {e}"),
        }
    }
}

#[test]
fn display_text_hides_a_literal_secret_and_keeps_a_slot() {
    let r = reg();
    let redactor = crate::privacy::Redactor::new(
        &crate::privacy::Privacy::default(),
        crate::privacy::Secrets::new(7),
    );
    let shown = |text: &str| r.display_text(text, &redactor).into_owned();
    assert_eq!(
        shown(r#"I encrypt "x" with AES using key "abc" as "y""#),
        r#"I encrypt "x" with AES using key "***" as "y""#
    );
    assert_eq!(
        shown(r#"I encrypt "x" with AES using key "<<key>>" as "y""#),
        r#"I encrypt "x" with AES using key "<<key>>" as "y""#
    );
    // A literal glued to a slot is still a literal.
    assert_eq!(
        shown(r#"I encrypt "x" with AES using key "ab<<key>>" as "y""#),
        r#"I encrypt "x" with AES using key "***" as "y""#
    );
    assert_eq!(
        shown(r#"I include "a.feature""#),
        r#"I include "a.feature""#
    );
    assert_eq!(shown("no such step"), "no such step");
}

#[test]
fn the_aes_encryption_step_resolves_to_its_builtin() {
    let (target, caps) = reg()
        .find(
            r#"I encrypt "555555" with AES using key "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f" as "otp""#,
        )
        .expect("pattern is unambiguous")
        .expect("step is declared");

    assert_eq!(target, StepId::EncryptWithAes);
    assert_eq!(
        caps,
        vec![
            "555555",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "otp",
        ]
    );
}

#[test]
fn global_suffix_picks_the_global_variant() {
    let (id, _) = reg()
        .find(r#"set variable "a" to "1" global"#)
        .unwrap()
        .unwrap();
    assert_eq!(id, StepId::SetVariableGlobal);
    let (id, _) = reg().find(r#"set variable "a" to "1""#).unwrap().unwrap();
    assert_eq!(id, StepId::SetVariable);
}

#[test]
fn unknown_method_is_not_a_known_step() {
    assert!(
        reg()
            .find(r#"I request "/ping" using HTTP POSTT"#)
            .unwrap()
            .is_none()
    );
}

#[test]
fn unknown_step_returns_none() {
    assert!(reg().find("I refund the order").unwrap().is_none());
}

#[test]
fn include_step_matches_a_bare_file() {
    let reg = Registry::new().unwrap();
    let (target, caps) = reg
        .find(r#"I include "flows/register.feature""#)
        .unwrap()
        .unwrap();
    assert!(matches!(
        target,
        StepTarget::Builtin {
            id: StepId::Include,
            ..
        }
    ));
    assert_eq!(caps, vec!["flows/register.feature".to_string()]);
}

#[test]
fn include_step_matches_file_and_scenario_name() {
    let reg = Registry::new().unwrap();
    let (target, caps) = reg
        .find(r#"I include "flows/admin.feature" scenario "Activate a user""#)
        .unwrap()
        .unwrap();
    assert!(matches!(
        target,
        StepTarget::Builtin {
            id: StepId::IncludeScenario,
            ..
        }
    ));
    assert_eq!(
        caps,
        vec![
            "flows/admin.feature".to_string(),
            "Activate a user".to_string(),
        ]
    );
}

#[test]
fn include_step_matches_with_prefix() {
    let reg = Registry::new().unwrap();
    let (target, caps) = reg
        .find(r#"I include "flows/register.feature" with prefix "buyer""#)
        .unwrap()
        .unwrap();
    assert!(matches!(
        target,
        StepTarget::Builtin {
            id: StepId::Include,
            ..
        }
    ));
    assert_eq!(
        caps,
        vec!["flows/register.feature".to_string(), "buyer".to_string()]
    );
}

#[test]
fn include_scenario_step_matches_with_prefix_and_table() {
    let reg = Registry::new().unwrap();
    let (target, caps) = reg
        .find(
            r#"I include "flows/admin.feature" scenario "Activate a user" with prefix "buyer" with:"#,
        )
        .unwrap()
        .unwrap();
    assert!(matches!(
        target,
        StepTarget::Builtin {
            id: StepId::IncludeScenario,
            ..
        }
    ));
    assert_eq!(
        caps,
        vec![
            "flows/admin.feature".to_string(),
            "Activate a user".to_string(),
            "buyer".to_string(),
        ]
    );
}

#[test]
fn include_step_matches_the_with_suffixed_form() {
    let reg = Registry::new().unwrap();
    let (target, caps) = reg
        .find(r#"I include "flows/register.feature" with:"#)
        .unwrap()
        .unwrap();
    assert!(matches!(
        target,
        StepTarget::Builtin {
            id: StepId::Include,
            ..
        }
    ));
    assert_eq!(caps, vec!["flows/register.feature".to_string()]);
}
