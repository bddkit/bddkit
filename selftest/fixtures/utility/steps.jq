# `utility` of one step that must be utility and one that must not, from `steps list --json`.
.[]
| select(.template == "I sleep <seconds> seconds" or (.template | startswith("variable \"<name>\" should be equal to")))
| "\(.template | split(" ")[0]) \(.utility)"
