# The first three words of every step the stream marks `utility`, in stream order.
select(.type == "step_started" and .utility) | .text | split(" ")[:3] | join(" ")
