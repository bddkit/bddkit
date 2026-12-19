//! The static call graph of macros and includes: one chain of hops, one cycle
//! rule and one nesting limit for any mix of the two.
//!
//! `Chain` is the shared part. The two walks that feed it live next to the
//! code that knows their bodies: `validate::check_include_call` (a feature or
//! an included scenario) and `Registry::walk_macro` (a macro body).

use crate::steps::StepId;
use std::path::PathBuf;

/// Nested calls of any mix that still run. The runner refuses the same call
/// (`depth >= MAX_DEPTH`), so what the check accepts the run executes.
pub const MAX_DEPTH: usize = 16;

/// `I include "<file>"` and its `scenario "<name>"` twin.
pub fn is_include(id: StepId) -> bool {
    matches!(id, StepId::Include | StepId::IncludeScenario)
}

/// A kind of call and the test that spots it on a chain.
type Probe = (&'static str, fn(&Node) -> bool);

/// What a call reaches: a macro of the registry or one scenario of a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Macro(usize),
    Template(usize),
    Include(PathBuf, String),
}

#[derive(Debug)]
struct Hop {
    node: Node,
    /// The step that was called, as written.
    label: String,
    /// `file:line` of the call.
    at: String,
}

/// The calls open at one point of a walk, outermost first, and what the walk
/// has learnt about macros it finished.
///
/// A walk stops at its first error, so a chain that refused a call is never
/// reused: `refused` only tells the caller that the message already names the
/// whole chain and needs no wrapper.
#[derive(Debug, Default)]
pub struct Chain {
    hops: Vec<Hop>,
    /// The longest the chain has been since the last `begin`.
    deepest: usize,
    /// Per macro, the nesting of its fully walked subtree, itself included.
    /// A macro body never carries a `with:` table, so this does not depend on
    /// where the macro was called from; an include node is not kept, its body
    /// can change with the row that calls it.
    heights: std::collections::HashMap<usize, usize>,
    refused: bool,
    /// Every template that was entered, in any order.
    reached: std::collections::BTreeSet<usize>,
}

impl Chain {
    /// Opens a call. A node already on the chain is a cycle; this is checked
    /// before the depth, so a cycle is never reported as a nesting error.
    pub fn enter(&mut self, node: Node, label: String, at: String) -> Result<(), String> {
        if let Node::Template(index) = node {
            self.reached.insert(index);
        }
        let repeats = self.hops.iter().position(|hop| hop.node == node);
        self.hops.push(Hop { node, label, at });
        self.deepest = self.deepest.max(self.hops.len());
        if let Some(start) = repeats {
            let hops = &self.hops[start..];
            let probes: [Probe; 3] = [
                ("templates", |n| matches!(n, Node::Template(_))),
                ("macros", |n| matches!(n, Node::Macro(_))),
                ("includes", |n| matches!(n, Node::Include(..))),
            ];
            let kinds: Vec<&str> = probes
                .into_iter()
                .filter(|(_, is)| hops.iter().any(|hop| is(&hop.node)))
                .map(|(name, _)| name)
                .collect();
            let kind = match kinds.as_slice() {
                [only] => (*only).to_string(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                [] => unreachable!("a repeated node matches one of the kinds"),
            };
            self.refused = true;
            return Err(format!("cycle in {kind}: {}", render(hops)));
        }
        if self.hops.len() > MAX_DEPTH {
            self.refused = true;
            return Err(format!(
                "nesting exceeds {MAX_DEPTH} (chain: {})",
                render(&self.hops)
            ));
        }
        Ok(())
    }

    /// The templates the walk entered.
    pub fn templates(&self) -> impl Iterator<Item = usize> + '_ {
        self.reached.iter().copied()
    }

    /// Whether the last `enter` or `finish` failed: its message is the chain.
    pub fn refused(&self) -> bool {
        self.refused
    }

    /// The macro just entered was walked in full before and fits here: the
    /// walk can be skipped. Its depth still counts for the calls above it.
    /// A subtree that does not fit is walked again, so the error names the
    /// real chain.
    pub fn known_to_fit(&mut self, index: usize) -> bool {
        let Some(height) = self.heights.get(&index) else {
            return false;
        };
        let reach = self.hops.len() + height - 1;
        if reach > MAX_DEPTH {
            return false;
        }
        self.deepest = self.deepest.max(reach);
        true
    }

    /// Starts measuring the macro just entered; returns what to hand `finish`.
    pub fn begin(&mut self) -> usize {
        std::mem::replace(&mut self.deepest, self.hops.len())
    }

    /// The macro just entered was walked in full: keep its height.
    pub fn finish(&mut self, index: usize, outer_deepest: usize) {
        self.heights
            .insert(index, self.deepest + 1 - self.hops.len());
        self.deepest = self.deepest.max(outer_deepest);
    }

    /// Closes the innermost call.
    pub fn leave(&mut self) {
        self.hops.pop();
    }
}

fn render(hops: &[Hop]) -> String {
    hops.iter()
        .map(|hop| format!("{} {}", hop.at, hop.label))
        .collect::<Vec<_>>()
        .join(" → ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(chain: &mut Chain, node: Node, line: usize) -> Result<(), String> {
        chain.enter(node, format!("call {line}"), format!("f.feature:{line}"))
    }

    #[test]
    fn sixteen_nested_calls_pass_and_the_seventeenth_fails() {
        let mut chain = Chain::default();
        for index in 0..MAX_DEPTH {
            assert_eq!(enter(&mut chain, Node::Macro(index), index + 1), Ok(()));
        }
        let error = enter(&mut chain, Node::Macro(MAX_DEPTH), MAX_DEPTH + 1).unwrap_err();
        assert!(error.contains("nesting exceeds 16"), "{error}");
        assert!(error.contains("f.feature:17"), "{error}");
    }

    #[test]
    fn a_repeated_node_is_a_cycle_naming_every_hop_with_its_line() {
        let mut chain = Chain::default();
        let file = Node::Include(PathBuf::from("b.feature"), "sb".into());
        enter(&mut chain, Node::Macro(0), 1).unwrap();
        enter(&mut chain, file.clone(), 2).unwrap();
        enter(&mut chain, Node::Macro(1), 3).unwrap();
        let error = enter(&mut chain, Node::Macro(0), 4).unwrap_err();
        assert!(
            error.starts_with("cycle in macros and includes: "),
            "{error}"
        );
        for line in 1..=4 {
            assert!(error.contains(&format!("f.feature:{line}")), "{error}");
        }
    }

    #[test]
    fn a_cycle_is_named_a_cycle_even_when_it_would_also_be_too_deep() {
        let mut chain = Chain::default();
        for index in 0..MAX_DEPTH {
            enter(&mut chain, Node::Macro(index), index + 1).unwrap();
        }
        let error = enter(&mut chain, Node::Macro(0), 17).unwrap_err();
        assert!(error.starts_with("cycle in macros: "), "{error}");
    }

    #[test]
    fn a_pure_include_cycle_keeps_its_wording() {
        let mut chain = Chain::default();
        let a = Node::Include(PathBuf::from("a.feature"), "sa".into());
        enter(&mut chain, a.clone(), 1).unwrap();
        let error = enter(&mut chain, a, 2).unwrap_err();
        assert!(error.starts_with("cycle in includes: "), "{error}");
    }
}
