//! The interpolated arguments of a step, with the slots that produced them.

use crate::feature::ExpandedStep;
use crate::steps::Args;
use crate::unique::Generator;
use crate::vars::{VarStack, interpolate_with};
use serde_json::{Value, json};

/// What a step's slots resolved to, as `step_started.vars` shows them:
/// `[expression, value]`. A value is `***` in a `secret` parameter or under a
/// sensitive name — by position, so a short one is hidden too — and the SQL
/// NULL is the JSON `null`; the rest goes through the file's set.
fn shown_slots(
    slots: Vec<(String, String)>,
    secret: bool,
    vars: &VarStack,
    redactor: &crate::privacy::Redactor,
    out: &mut Vec<Value>,
) {
    for (expression, value) in slots {
        let name = expression.split('(').next().unwrap_or_default();
        let shown = if secret || vars.is_secret(name) {
            redactor.show(true, &value).into()
        } else if value == crate::vars::NULL_SENTINEL {
            Value::Null
        } else {
            redactor.shown(name, &value).into()
        };
        out.push(json!([expression, shown]));
    }
}

/// The interpolated arguments of a step and, beside them, the slots that
/// produced them — from the same pass, because `<<unique()>>` would draw a new
/// value on a second one.
pub(super) fn prepare(
    step: &ExpandedStep,
    caps: &[String],
    params: &[crate::steps::expression::Param],
    vars: &VarStack,
    redactor: &crate::privacy::Redactor,
    generator: &Generator,
    raw_docstring: bool,
) -> Result<(Args, Vec<Value>), String> {
    let mut shown = Vec::new();
    // Substitution applies to arguments, the doc string, and table cells —
    // never to the whole step text.
    let mut resolved = Vec::with_capacity(caps.len());
    let mut cap_slots = Vec::with_capacity(caps.len());
    for c in caps {
        let mut slots = Vec::new();
        resolved.push(interpolate_with(c, vars, generator, &mut slots)?);
        cap_slots.push(slots);
    }
    let caps = resolved;
    // A typed parameter matched either a literal of its type or a whole
    // `<<…>>` slot. Only a slot's value can still be the wrong type, and this
    // is the first point where that value exists (invariant 1).
    for (param, value) in params.iter().zip(&caps) {
        param.check(value)?;
        if param.ty.secret {
            redactor.secret(value);
        }
    }
    // After every secret parameter is registered: a value given to one
    // parameter and quoted by another is hidden in both.
    for (i, slots) in cap_slots.into_iter().enumerate() {
        let secret = params.get(i).is_some_and(|param| param.ty.secret);
        shown_slots(slots, secret, vars, redactor, &mut shown);
    }
    let docstring = if raw_docstring {
        step.docstring.clone()
    } else {
        let mut slots = Vec::new();
        let doc = step
            .docstring
            .as_ref()
            .map(|d| interpolate_with(d, vars, generator, &mut slots))
            .transpose()?;
        shown_slots(slots, false, vars, redactor, &mut shown);
        doc
    };
    let mut slots = Vec::new();
    let table = step
        .table
        .as_ref()
        .map(|rows| {
            rows.iter()
                .map(|r| {
                    r.iter()
                        .map(|c| interpolate_with(c, vars, generator, &mut slots))
                        .collect::<Result<Vec<_>, _>>()
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    shown_slots(slots, false, vars, redactor, &mut shown);
    Ok((
        Args {
            caps,
            docstring,
            table,
        },
        shown,
    ))
}
