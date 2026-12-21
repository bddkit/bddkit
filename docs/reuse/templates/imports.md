# Reading the caller's variables

A template is isolated: it sees its parameters and what its `Background` sets. `@imports(a,b)` on the scenario names the caller's variables the template reads, the way `@exports` names what it returns. The tag keeps session ids and keys out of the text of the call.

```gherkin
# steps/session.feature
@exports(session_id,session_secret)
Scenario: I log in as "{name:text}"
  Given set variable "session_id" to "s-<<name>>"
  And set variable "session_secret" to "k-<<name>>"

@imports(session_id,session_secret)
Scenario: I see my profile
  Given I sign the next request with Hawk id "<<session_id>>" and key "<<session_secret>>"
  When I request "/me"
  Then the response code is 200
```

```gherkin
# features/profile.feature
When I log in as "ada"
Then I see my profile
```

- The values are read in the caller's scope, as a `<<name>>` in the calling step would read them, and bound after the parameters and before the `Background`. A variable that is secret in the caller is secret in the template.
- A name the caller has not set fails the call with class `input`, naming the template and the variable. No step of the template runs, and no `Background` either.
- A change the template makes to an imported variable does not reach the caller. To return it, name it in `@exports` as well. The two tags may share a name. A glob in `@exports` skips imports, as it skips parameters.
- A template imports from the scope that calls it. A template that calls another one imports what the inner one needs.
- A template without the tag sees nothing of the caller.
- An empty name, a glob, and a name that is also a parameter or the `@docstring` variable are exit 2 with the `file:line` of the template. A glob would hide the dependency the tag is there to show.
- Variables live for the whole feature file, so an import can pick up a value that an earlier scenario of the file left behind, as a `<<name>>` does.
- `bddkit run steps/session.feature` runs a template with imports from its `Examples`, which needs a column for each import, as for a parameter. A template with imports and no `Examples` is not runnable on its own.
- `bddkit steps list templates --json` shows the names under `imports`.
