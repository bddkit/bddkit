# Every evidence event as `<group> <kind> <content>`, newlines inside the
# content written as `/` so one event stays one line.
select(.type == "evidence")
| .group + " " + .kind + " " + (.content | gsub("\n"; "/"))
