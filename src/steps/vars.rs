use crate::diagnostic::{DUMP_BODY, truncate};
use crate::failure::StepError;
use crate::polling::{AttemptError, AttemptResult};
use crate::world::World;
use aes::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bddkit_crate_json::{PathErrorKind, matcher, path};
use std::fmt::Write as _;

use regex::Regex;

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_aes256_key(key_hex: &str) -> Result<[u8; 32], StepError> {
    if key_hex.len() != 64 {
        return Err(StepError::input(
            "AES-256 key must be exactly 64 hexadecimal characters",
        ));
    }

    let mut key = [0; 32];
    for (byte, pair) in key.iter_mut().zip(key_hex.as_bytes().as_chunks::<2>().0) {
        let high = hex_nibble(pair[0]).ok_or_else(|| {
            StepError::input("AES-256 key must contain only hexadecimal characters")
        })?;
        let low = hex_nibble(pair[1]).ok_or_else(|| {
            StepError::input("AES-256 key must contain only hexadecimal characters")
        })?;
        *byte = (high << 4) | low;
    }
    Ok(key)
}

fn encrypt_aes256_cbc(plaintext: &str, key: &[u8; 32], iv: &[u8; 16]) -> String {
    let ciphertext = cbc::Encryptor::<aes::Aes256>::new(key.into(), iv.into())
        .encrypt_padded_vec::<Pkcs7>(plaintext.as_bytes());
    STANDARD.encode(ciphertext)
}

pub fn encrypt_with_aes(
    world: &mut World,
    plaintext: &str,
    key_hex: &str,
    prefix: &str,
) -> Result<(), StepError> {
    let key = decode_aes256_key(key_hex)?;
    let mut iv = [0; 16];
    getrandom::fill(&mut iv).map_err(|_| StepError::host("failed to read system entropy"))?;
    let ciphertext = encrypt_aes256_cbc(plaintext, &key, &iv);
    let iv_hex = iv.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });

    world.vars.set(&format!("{prefix}_ciphertext"), ciphertext);
    world.vars.set(&format!("{prefix}_ivHex"), iv_hex);
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "step functions share one signature"
)]
pub fn set_variable(w: &mut World, name: &str, value: &str, global: bool) -> Result<(), StepError> {
    if global {
        if w.vars.shadowed_by_frame(name) {
            w.warnings.push(format!(
                "variable {name:?} was set global, but a file-level variable of the same name shadows it: <<{name}>> still reads the file-level value"
            ));
        }
        w.vars.set_global(name, value.to_string());
    } else {
        w.vars.set(name, value.to_string());
    }
    Ok(())
}

/// Scalar values are stored as-is; strings without JSON quotes.
fn scalar(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn extract_json_from_variable(
    w: &mut World,
    p: &str,
    source: &str,
    name: &str,
    global: bool,
) -> Result<(), StepError> {
    let v = variable_json(w, source).map_err(AttemptError::into_error)?;
    let value = if path::ends_in_count(p) {
        path::count(&v, p).map(|n| n.to_string())
    } else {
        path::read(&v, p).map(scalar)
    }
    .map_err(|e| guarded(w, StepError::input(e.to_string())))?;
    set_variable(w, name, &value, global)
}

/// The first capture group of the first match — never the whole match, so a
/// pattern without a group is an error rather than a silent change of meaning.
pub fn extract_regex_from_variable(
    w: &mut World,
    pattern: &str,
    source: &str,
    name: &str,
    global: bool,
) -> Result<(), StepError> {
    let re = Regex::new(pattern)
        .map_err(|e| StepError::input(format!("invalid regex {pattern:?}: {e}")))?;
    if re.captures_len() < 2 {
        return Err(StepError::input(format!(
            "regex {pattern:?} has no capture group to extract"
        )));
    }
    let text = variable(w, source).map_err(AttemptError::into_error)?;
    let caps = re.captures(text).ok_or_else(|| {
        StepError::input(format!(
            "regex {pattern:?} does not match variable {source:?}: {text:?}"
        ))
    })?;
    let value = caps
        .get(1)
        .ok_or_else(|| {
            StepError::input(format!(
                "capture group 1 of {pattern:?} did not take part in the match"
            ))
        })?
        .as_str()
        .to_string();
    set_variable(w, name, &value, global)
}

fn variable<'a>(w: &'a World, name: &str) -> Result<&'a str, AttemptError> {
    w.vars
        .get(name)
        .ok_or_else(|| AttemptError::input(format!("variable {name:?} is not set")))
}

fn variable_json(w: &World, name: &str) -> Result<serde_json::Value, AttemptError> {
    serde_json::from_str(variable(w, name)?)
        .map_err(|e| AttemptError::input(format!("variable {name:?} is not valid JSON: {e}")))
}

/// A message that quotes a value of the document: masked first, then cut, so a
/// secret longer than the cut cannot show as an unmasked prefix. The cut holds
/// under `--reveal` too. The cut is per line: a mismatch puts `expected:` and
/// `actual:` on lines of their own, and a long `expected` must not push the
/// `actual:` line out of the message. The crate's pretty-printed documents run
/// to many lines, so the whole message has a ceiling of four cuts as well.
fn guarded(w: &World, error: StepError) -> StepError {
    error.wrap(|m| {
        let lines: Vec<String> = w
            .redactor
            .mask(m)
            .split('\n')
            .map(|line| truncate(line, DUMP_BODY))
            .collect();
        truncate(&lines.join("\n"), 4 * DUMP_BODY)
    })
}

fn guarded_attempt(w: &World, error: AttemptError) -> AttemptError {
    match error {
        AttemptError::NotYet(e) => AttemptError::NotYet(guarded(w, e)),
        AttemptError::Fatal(e) => AttemptError::Fatal(guarded(w, e)),
    }
}

/// Nothing runs between two attempts, so a variable cannot change under an
/// armed `I expect the next assertion to pass …`: a mismatch is final, and
/// polling it again would only burn the timeout to report the same thing.
fn settled(result: AttemptResult) -> AttemptResult {
    result.map_err(|e| AttemptError::Fatal(e.into_error()))
}

pub fn variable_equals(w: &World, name: &str, expected: &str, negate: bool) -> AttemptResult {
    let got = variable(w, name)?;
    match (got == expected, negate) {
        (true, false) | (false, true) => Ok(()),
        (false, false) => Err(AttemptError::assertion(format!(
            "    expected: {expected}\n    actual:   {got}"
        ))),
        (true, true) => Err(AttemptError::assertion(format!(
            "value must not equal {expected:?}, but it does"
        ))),
    }
}

fn subject(name: &str) -> String {
    format!("variable {name:?}")
}

pub fn variable_contains(w: &World, name: &str, needle: &str, negate: bool) -> AttemptResult {
    let text = variable(w, name)?;
    settled(check_contains(&subject(name), text, needle, negate))
}

pub fn variable_matches(w: &World, name: &str, pattern: &str, negate: bool) -> AttemptResult {
    let text = variable(w, name)?;
    settled(check_matches(&subject(name), text, pattern, negate))
}

pub fn variable_empty(w: &World, name: &str) -> AttemptResult {
    settled(check_empty(&subject(name), variable(w, name)?))
}

#[derive(Clone, Copy)]
pub enum Count {
    Exactly,
    AtLeast,
    AtMost,
}

/// `the JSON node "{path}" of variable "{name}" should have [at least|at most]
/// {count} elements`, counted by the rule of `#`.
pub fn variable_node_count(
    w: &World,
    p: &str,
    name: &str,
    expected: &str,
    how: Count,
) -> AttemptResult {
    let want: usize = expected
        .parse()
        .map_err(|_| AttemptError::input(format!("invalid count {expected:?}")))?;
    let document = variable_json(w, name)?;
    let result = match path::count(&document, p) {
        Ok(actual) => {
            let (holds, words) = match how {
                Count::Exactly => (actual == want, ""),
                Count::AtLeast => (actual >= want, "at least "),
                Count::AtMost => (actual <= want, "at most "),
            };
            if holds {
                Ok(())
            } else {
                Err(AttemptError::assertion(format!(
                    "    expected: node {p:?} of variable {name:?} to have {words}{want} elements\n    actual:   {actual}"
                )))
            }
        }
        // Nothing there, or too many to count, is about the document. Every
        // other kind, one added later included, is the path being wrong.
        Err(e) if matches!(e.kind(), PathErrorKind::NotFound | PathErrorKind::Ambiguous) => {
            Err(AttemptError::assertion(e.to_string()))
        }
        Err(e) => Err(AttemptError::input(e.to_string())),
    };
    settled(result.map_err(|e| guarded_attempt(w, e)))
}

/// The doc string of a JSON step, parsed. Shared by the body and the variable steps.
pub(super) fn expected_json(docstring: Option<&String>) -> Result<serde_json::Value, AttemptError> {
    let expected_src = docstring
        .ok_or_else(|| AttemptError::input("step requires a doc string with JSON".to_string()))?;
    bddkit_crate_json::parse_expected(expected_src).map_err(|e| AttemptError::input(e.to_string()))
}

pub(super) fn check_contains_json(
    actual: &serde_json::Value,
    expected: &serde_json::Value,
) -> AttemptResult {
    matcher::contains(actual, expected).map_err(|m| AttemptError::not_yet(m.to_string()))
}

pub(super) fn check_equals_json(
    actual: &serde_json::Value,
    expected: &serde_json::Value,
) -> AttemptResult {
    matcher::equals(actual, expected).map_err(|m| AttemptError::not_yet(m.to_string()))
}

pub(super) fn check_not_contains_json(
    subject: &str,
    actual: &serde_json::Value,
    expected: &serde_json::Value,
) -> AttemptResult {
    matcher::not_contains(actual, expected)
        .map_err(|unexpected| AttemptError::not_yet(unexpected.describe(subject)))
}

/// The raw-text checks, over whichever text `subject` names: the response
/// body or a variable (issue #39).
pub(super) fn check_empty(subject: &str, text: &str) -> AttemptResult {
    if text.trim().is_empty() {
        Ok(())
    } else {
        Err(AttemptError::not_yet(format!(
            "    expected: empty {subject}\n    actual:   {text:?}"
        )))
    }
}

pub(super) fn check_contains(
    subject: &str,
    text: &str,
    needle: &str,
    negate: bool,
) -> AttemptResult {
    if text.contains(needle) != negate {
        return Ok(());
    }
    let not = if negate { "NOT " } else { "" };
    Err(AttemptError::not_yet(format!(
        "    expected {subject} to {not}contain: {needle:?}\n    actual {subject}:\n{text}"
    )))
}

pub(super) fn check_matches(
    subject: &str,
    text: &str,
    pattern: &str,
    negate: bool,
) -> AttemptResult {
    let re = Regex::new(pattern)
        .map_err(|e| AttemptError::input(format!("invalid regex {pattern:?}: {e}")))?;
    if re.is_match(text) != negate {
        return Ok(());
    }
    let not = if negate { "NOT " } else { "" };
    Err(AttemptError::not_yet(format!(
        "    expected {subject} to {not}match: {pattern}\n    actual {subject}:\n{text}"
    )))
}

fn json_check(
    w: &World,
    name: &str,
    docstring: Option<&String>,
    check: impl FnOnce(&serde_json::Value, &serde_json::Value) -> AttemptResult,
) -> AttemptResult {
    let expected = expected_json(docstring)?;
    settled(check(&variable_json(w, name)?, &expected).map_err(|e| guarded_attempt(w, e)))
}

pub fn variable_contains_json(w: &World, name: &str, docstring: Option<&String>) -> AttemptResult {
    json_check(w, name, docstring, check_contains_json)
}

pub fn variable_equals_json(w: &World, name: &str, docstring: Option<&String>) -> AttemptResult {
    json_check(w, name, docstring, check_equals_json)
}

pub fn variable_not_contains_json(
    w: &World,
    name: &str,
    docstring: Option<&String>,
) -> AttemptResult {
    json_check(w, name, docstring, |actual, expected| {
        check_not_contains_json(&subject(name), actual, expected)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use std::sync::Arc;

    fn world() -> World {
        World::new(
            Arc::new(crate::unique::Generator::new()),
            None,
            crate::options::Options::default(),
            crate::artifacts::Artifacts::for_test(),
        )
    }

    #[test]
    fn aes256_cbc_matches_a_known_fixed_vector() {
        let key =
            decode_aes256_key("000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")
                .expect("valid key");
        let iv = [
            0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
            0x1e, 0x1f,
        ];

        assert_eq!(
            encrypt_aes256_cbc("555555", &key, &iv),
            "NHHyjRAmNadQ7tSNhxFESA=="
        );
    }

    #[test]
    fn aes_step_exports_decryptable_ciphertext_and_lowercase_iv() {
        let mut world = world();
        let key = [0x11; 32];
        encrypt_with_aes(&mut world, "plain text", &"11".repeat(32), "otp")
            .expect("encryption succeeds");

        let iv_hex = world.vars.get("otp_ivHex").expect("IV exported");
        assert_eq!(iv_hex.len(), 32);
        assert!(
            iv_hex
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
        let iv: Vec<u8> = iv_hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII hex"), 16)
                    .expect("valid hex")
            })
            .collect();
        let ciphertext = STANDARD
            .decode(
                world
                    .vars
                    .get("otp_ciphertext")
                    .expect("ciphertext exported"),
            )
            .expect("valid Base64");
        let plaintext = cbc::Decryptor::<aes::Aes256>::new_from_slices(&key, &iv)
            .expect("fixed key and IV sizes")
            .decrypt_padded_vec::<Pkcs7>(&ciphertext)
            .expect("valid padding");

        assert_eq!(plaintext, b"plain text");
    }

    #[test]
    fn aes_step_rejects_non_hex_key_without_exports() {
        let mut world = world();
        let error = encrypt_with_aes(&mut world, "secret", &"z0".repeat(32), "otp")
            .expect_err("non-hex key is rejected");

        assert!(error.message.contains("hexadecimal"), "{error}");
        assert_eq!(world.vars.get("otp_ciphertext"), None);
        assert_eq!(world.vars.get("otp_ivHex"), None);
    }

    #[test]
    fn aes_step_rejects_non_256_bit_key_without_exports() {
        let mut world = world();
        let error = encrypt_with_aes(&mut world, "secret", &"11".repeat(16), "otp")
            .expect_err("short key is rejected");

        assert!(error.message.contains("64"), "{error}");
        assert_eq!(world.vars.get("otp_ciphertext"), None);
        assert_eq!(world.vars.get("otp_ivHex"), None);
    }

    #[test]
    fn a_secret_longer_than_the_cut_is_masked_not_cut_to_a_prefix() {
        let secret = format!("s3cr3t-{}", "x".repeat(700));
        let mut w = world_with("out", &format!(r#"{{"k":"{secret}"}}"#));
        w.set_redactor(crate::privacy::Redactor::new(
            &crate::privacy::Privacy::default(),
            crate::privacy::Secrets::new(1),
        ));
        w.redactor.secret(&secret);
        let long = guarded(&w, StepError::assertion(format!("found: {secret}")));
        assert!(!long.message.contains("s3cr3t"), "{}", long.message);
        assert!(long.message.contains("***"), "{}", long.message);
        let input = guarded(&w, StepError::input("x"));
        assert_eq!(input.kind, crate::failure::FailureKind::Input);
        let not_yet = guarded_attempt(&w, AttemptError::not_yet(secret.clone()));
        assert!(matches!(&not_yet, AttemptError::NotYet(e) if !e.message.contains("s3cr3t")));
        let fatal = guarded_attempt(&w, AttemptError::assertion(secret.clone()));
        assert!(matches!(fatal, AttemptError::Fatal(_)));
    }

    #[test]
    fn a_long_expected_value_does_not_push_the_actual_line_out() {
        let w = world_with("out", r#"{"k":"short"}"#);
        let expected = format!(r#"{{"k":"{}"}}"#, "e".repeat(900));
        let doc = Some(expected);
        let e = variable_equals_json(&w, "out", doc.as_ref()).expect_err("differs");
        let message = e.into_error().message;
        assert!(message.contains("actual:   \"short\""), "{message}");
        assert!(message.contains('…'), "{message}");
    }

    #[test]
    fn a_pretty_printed_document_in_a_message_is_bounded() {
        let w = world();
        let pretty = serde_json::to_string_pretty(&serde_json::json!({"k": vec![1; 5000]}))
            .unwrap_or_default();
        let e = guarded(&w, StepError::assertion(pretty));
        assert!(
            e.message.chars().count() <= 4 * DUMP_BODY + 1,
            "{}",
            e.message.len()
        );
    }

    #[test]
    fn extract_failure_quoting_a_long_secret_is_masked() {
        let secret = format!("s3cr3t-{}", "y".repeat(700));
        let mut w = world_with("out", r#"{"k":1}"#);
        w.set_redactor(crate::privacy::Redactor::new(
            &crate::privacy::Privacy::default(),
            crate::privacy::Secrets::new(1),
        ));
        w.redactor.secret(&secret);
        let e = extract_json_from_variable(&mut w, &format!("$.{secret}"), "out", "v", false)
            .expect_err("missing key");
        assert!(!e.message.contains("s3cr3t"), "{}", e.message);
    }

    fn world_with(name: &str, value: &str) -> World {
        let mut w = world();
        w.vars.set(name, value.to_string());
        w
    }

    #[test]
    fn a_json_step_over_a_non_json_variable_names_the_variable_and_the_parse_error() {
        let w = world_with("out", "not json");
        let doc = r#"{"a": 1}"#.to_string();
        let Err(AttemptError::Fatal(msg)) = variable_contains_json(&w, "out", Some(&doc)) else {
            panic!("a non-JSON variable must be fatal");
        };
        assert!(
            msg.message
                .contains(r#"variable "out" is not valid JSON: expected"#),
            "{msg}"
        );
    }

    #[test]
    fn contains_json_over_a_multi_line_variable_uses_the_body_matcher() {
        let w = world_with("out", "{\n  \"id\": 7,\n  \"tags\": [\"a\", \"b\"]\n}\n");
        let doc = r#"{"id": "@variableType(int)", "tags": ["b"]}"#.to_string();
        assert_eq!(variable_contains_json(&w, "out", Some(&doc)), Ok(()));
    }

    #[test]
    fn a_text_mismatch_over_a_variable_is_fatal_not_not_yet() {
        let w = world_with("id", "abc");
        assert!(matches!(
            variable_matches(&w, "id", r"^\d+$", false),
            Err(AttemptError::Fatal(_))
        ));
    }

    #[test]
    fn variable_equals_mismatch_is_fatal() {
        let w = world_with("x", "1");
        assert!(matches!(
            variable_equals(&w, "x", "2", false),
            Err(AttemptError::Fatal(_))
        ));
    }

    #[test]
    fn an_unset_variable_is_fatal_with_the_variable_equals_message() {
        let Err(AttemptError::Fatal(msg)) = variable_empty(&world(), "nope") else {
            panic!("an unset variable must be fatal");
        };
        assert_eq!(msg.message, r#"variable "nope" is not set"#);
    }

    #[test]
    fn extract_regex_takes_the_first_group_of_the_first_match() {
        let mut w = world_with("out", "id=12 id=34");
        extract_regex_from_variable(&mut w, r"id=(\d+)", "out", "id", false).expect("matches");
        assert_eq!(w.vars.get("id"), Some("12"));
    }

    #[test]
    fn extract_regex_without_a_capture_group_is_refused() {
        let mut w = world_with("out", "id=12");
        let err = extract_regex_from_variable(&mut w, r"id=\d+", "out", "id", false).unwrap_err();
        assert!(err.message.contains("no capture group"), "{err}");
    }

    /// Every variable already outlives its scenario, so only a macro frame
    /// can tell `global` apart: what is not global is gone once it pops.
    #[test]
    fn extract_json_from_variable_global_outlives_a_macro_frame() {
        let mut w = world_with("out", r#"{"data": {"id": 5}}"#);
        w.vars.push_frame();
        extract_json_from_variable(&mut w, "data.id", "out", "kept", true).expect("path exists");
        extract_json_from_variable(&mut w, "data.id", "out", "dropped", false)
            .expect("path exists");
        w.vars.pop_frame(&[]).expect("a frame was pushed");
        assert_eq!(
            (w.vars.get("kept"), w.vars.get("dropped")),
            (Some("5"), None)
        );
    }

    #[test]
    fn a_global_write_shadowed_by_a_file_level_variable_warns() {
        let mut w = world_with("x", "a");
        set_variable(&mut w, "x", "b", true).expect("global write succeeds");
        assert_eq!(
            w.vars.get("x"),
            Some("a"),
            "the file-level value still wins"
        );
        assert_eq!(w.warnings.len(), 1);
        assert!(w.warnings[0].contains("\"x\""), "{}", w.warnings[0]);
    }

    #[test]
    fn a_global_write_with_no_shadowing_frame_is_silent() {
        let mut w = world();
        set_variable(&mut w, "x", "a", true).expect("global write succeeds");
        assert!(w.warnings.is_empty());
    }

    #[test]
    fn extract_regex_from_variable_global_outlives_a_macro_frame() {
        let mut w = world_with("out", "id=12");
        w.vars.push_frame();
        extract_regex_from_variable(&mut w, r"id=(\d+)", "out", "kept", true).expect("matches");
        extract_regex_from_variable(&mut w, r"id=(\d+)", "out", "dropped", false).expect("matches");
        w.vars.pop_frame(&[]).expect("a frame was pushed");
        assert_eq!(
            (w.vars.get("kept"), w.vars.get("dropped")),
            (Some("12"), None)
        );
    }

    const ACCOUNTS: &str =
        r#"{"accounts":[{"currency":"eur"},{"currency":"eur"},{"currency":"usd"}]}"#;

    fn failure(result: AttemptResult) -> (crate::failure::FailureKind, String) {
        let Err(AttemptError::Fatal(error)) = result else {
            panic!("expected a final failure");
        };
        (error.kind, error.message)
    }

    #[test]
    fn extract_from_a_variable_picks_the_one_element_a_filter_matches() {
        let mut w = world_with("out", ACCOUNTS);
        extract_json_from_variable(&mut w, "accounts[currency=usd].currency", "out", "c", false)
            .expect("one match");
        assert_eq!(w.vars.get("c"), Some("usd"));

        let error = extract_json_from_variable(
            &mut w,
            "accounts[currency=eur].currency",
            "out",
            "c",
            false,
        )
        .expect_err("two matches");
        assert_eq!(error.kind, crate::failure::FailureKind::Input);
        assert_eq!(
            error.message,
            "2 elements of accounts match currency=eur; narrow the filter or use an index"
        );
    }

    #[test]
    fn extract_from_a_variable_stores_a_count() {
        let mut w = world_with("out", ACCOUNTS);
        for (path, want) in [("accounts.#", "3"), ("accounts[currency=eur].#", "2")] {
            extract_json_from_variable(&mut w, path, "out", "n", false).expect("a count");
            assert_eq!(w.vars.get("n"), Some(want), "{path}");
        }
    }

    #[test]
    fn a_variable_count_step_holds_on_the_boundary_and_fails_one_off_it() {
        let w = world_with("out", ACCOUNTS);
        let eur = "accounts[currency=eur]";
        for (path, how, want, holds) in [
            ("accounts", Count::Exactly, "3", true),
            ("accounts", Count::Exactly, "2", false),
            ("accounts", Count::Exactly, "4", false),
            (eur, Count::AtLeast, "2", true),
            (eur, Count::AtLeast, "3", false),
            (eur, Count::AtMost, "2", true),
            (eur, Count::AtMost, "1", false),
            ("accounts[currency=gbp]", Count::Exactly, "0", true),
        ] {
            let result = variable_node_count(&w, path, "out", want, how);
            assert_eq!(result.is_ok(), holds, "{path} {want}");
        }
        let (kind, message) = failure(variable_node_count(&w, eur, "out", "1", Count::AtMost));
        assert_eq!(kind, crate::failure::FailureKind::Assertion);
        assert_eq!(
            message,
            "    expected: node \"accounts[currency=eur]\" of variable \"out\" to have at most 1 elements\n    actual:   2"
        );
    }

    #[test]
    fn a_variable_count_step_classes_a_document_miss_apart_from_bad_input() {
        use crate::failure::FailureKind::{Assertion, Input};
        let mut w = world_with("out", ACCOUNTS);
        w.vars.set("text", "not json".to_string());
        for (path, name, kind) in [
            ("missing", "out", Assertion),
            ("accounts[", "out", Input),
            ("accounts[0].currency", "out", Input),
            ("accounts", "text", Input),
            ("accounts", "nope", Input),
        ] {
            let got = failure(variable_node_count(&w, path, name, "1", Count::Exactly));
            assert_eq!(got.0, kind, "{path} of {name}: {}", got.1);
        }
    }

    #[test]
    fn extract_from_a_variable_names_the_missing_path() {
        let mut w = world_with("out", ACCOUNTS);
        let error = extract_json_from_variable(&mut w, "accounts[0].missing", "out", "c", false)
            .expect_err("nothing there");
        assert_eq!(error.kind, crate::failure::FailureKind::Input);
        assert_eq!(
            error.message,
            "path root.accounts[0].missing does not exist"
        );
    }
}
