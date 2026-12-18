# The first word of every step the stream marks `utility`, in stream order.
select(.type == "step_started" and .utility) | .text | split(" ")[0]
