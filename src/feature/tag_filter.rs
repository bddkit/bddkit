use super::strip_at;

/// Selects scenarios by tag. `~name` excludes, as in Behat, and an exclusion
/// wins over an inclusion. An empty filter lets everything through.
pub struct TagFilter {
    wanted: Vec<String>,
    excluded: Vec<String>,
}

impl TagFilter {
    pub fn new(tags: &[String]) -> Self {
        let mut filter = Self {
            wanted: Vec::new(),
            excluded: Vec::new(),
        };
        for tag in tags {
            match tag.strip_prefix('~') {
                Some(not) => filter.excluded.push(strip_at(not).to_string()),
                None => filter.wanted.push(strip_at(tag).to_string()),
            }
        }
        filter
    }

    /// Tags are selected if none of them is excluded and, when some tags are
    /// requested, at least one of those is among them.
    fn matches<'a>(&self, tags: impl IntoIterator<Item = &'a String>) -> bool {
        let mut found = self.wanted.is_empty();
        for tag in tags {
            let tag = strip_at(tag);
            if self.excluded.iter().any(|e| e == tag) {
                return false;
            }
            found = found || self.wanted.iter().any(|w| w == tag);
        }
        found
    }

    /// Whether the row from the `Examples` block on `examples_line` (`None` for
    /// a plain scenario) is selected, by the scenario's tags and its block's
    /// taken together.
    pub fn selects_row(&self, sc: &gherkin::Scenario, examples_line: Option<usize>) -> bool {
        let block = sc
            .examples
            .iter()
            .filter(|ex| Some(ex.position.line) == examples_line)
            .flat_map(|ex| &ex.tags);
        self.matches(sc.tags.iter().chain(block))
    }
}

#[cfg(test)]
mod tests {
    use super::TagFilter;
    use crate::feature::LoadedFeature;

    #[test]
    fn an_empty_filter_matches_every_scenario() {
        let f = TagFilter::new(&[]);
        assert!(f.matches(&[]));
    }

    #[test]
    fn matches_when_one_of_the_wanted_tags_is_present() {
        let f = TagFilter::new(&["smoke".to_string(), "slow".to_string()]);
        assert!(f.matches(&["slow".to_string()]));
    }

    #[test]
    fn a_leading_at_sign_is_optional_on_the_argument() {
        let f = TagFilter::new(&["@smoke".to_string()]);
        assert!(f.matches(&["smoke".to_string()]));
    }

    #[test]
    fn a_leading_at_sign_is_optional_on_the_gherkin_tag() {
        let f = TagFilter::new(&["smoke".to_string()]);
        assert!(f.matches(&["@smoke".to_string()]));
    }

    #[test]
    fn matches_a_scenario_that_carries_several_tags() {
        let f = TagFilter::new(&["slow".to_string()]);
        assert!(f.matches(&[
            "@billing".to_string(),
            "@slow".to_string(),
            "@wip".to_string(),
        ]));
    }

    #[test]
    fn an_untagged_scenario_is_rejected_by_a_non_empty_filter() {
        let f = TagFilter::new(&["smoke".to_string()]);
        assert!(!f.matches(&[]));
    }

    #[test]
    fn an_unrelated_tag_does_not_match() {
        let f = TagFilter::new(&["smoke".to_string()]);
        assert!(!f.matches(&["wip".to_string()]));
    }

    fn filter(tags: &[&str]) -> TagFilter {
        TagFilter::new(&tags.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    fn tags(tags: &[&str]) -> Vec<String> {
        tags.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_list_of_exclusions_only_selects_everything_else() {
        let f = filter(&["~slow", "~wip"]);
        assert!(f.matches(&tags(&[])));
        assert!(f.matches(&tags(&["@smoke"])));
        assert!(!f.matches(&tags(&["@wip"])));
    }

    #[test]
    fn an_exclusion_wins_over_an_inclusion() {
        let f = filter(&["smoke", "~slow"]);
        assert!(f.matches(&tags(&["smoke"])));
        assert!(!f.matches(&tags(&["smoke", "slow"])));
        assert!(!f.matches(&tags(&["wip"])));
    }

    #[test]
    fn an_excluded_tag_may_be_written_with_an_at_sign() {
        assert!(!filter(&["~@slow"]).matches(&tags(&["@slow"])));
    }

    /// The tags of a row are the scenario's and its block's together: neither
    /// side alone may bring back a row the other one excludes.
    #[test]
    fn an_exclusion_sees_the_scenario_and_the_examples_block_together() {
        let src = "\
Feature: f
  Scenario Outline: plain
    When x <n>

    @slow
    Examples:
      | n |
      | 1 |

    Examples:
      | n |
      | 2 |

  @slow
  Scenario Outline: tagged
    When x <n>

    Examples:
      | n |
      | 3 |
";
        let lf = LoadedFeature::from_text("t.feature".into(), src).expect("parses");
        let f = filter(&["~slow"]);
        let kept: Vec<String> = lf
            .scenarios()
            .flat_map(|sc| {
                lf.expand(sc.scenario)
                    .into_iter()
                    .filter(|ex| lf.selects_row(&f, sc.scenario, ex))
                    .map(|ex| ex.steps[0].text.clone())
            })
            .collect();
        assert_eq!(kept, ["x 2"]);
    }
}
