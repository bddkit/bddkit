# `utility` of one step of the exec plugin that must be utility and one that must not, from `steps list --json`.
.[]
| select(.template | startswith("the command environment variable") or startswith("I run the command \"<command>\"") and (contains("background") | not))
| "\(.template | split(" ")[:3] | join(" ")) \(.utility)"
