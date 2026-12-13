# rachi-wm-runtime

What the window-manager daemons (`rachi-wmd`, `rachi-layoutd`) share: `selection` (the one enabled `wm.*`
module and its contract), `choice` (which `Compositor` it becomes; `--dev-compositor mem` for tests) and
`relay` (re-subscribing a lost event stream, stopping when the compositor is gone for good). Moved out of
`rachi-wmd` because a tool may not depend on a tool.
