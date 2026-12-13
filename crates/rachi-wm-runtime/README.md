# rachi-wm-runtime

What the window-manager daemons (`rachi-wmd`, `rachi-layoutd`) share: `selection` (the one enabled `wm.*`
module and its contract), `choice` (which `Compositor` it becomes; `--dev-compositor mem` for tests) and
`relay` (re-subscribing a lost event stream, stopping when the compositor is gone for good). Moved out of
`rachi-wmd` because a tool may not depend on a tool.
`layout` is the service of `rachi-layoutd` (`layout.*` requests and the event loop over a `Compositor`), kept here so
`rachi layout` can be tested against it. It starts by learning the workspaces and meeting the windows already there, and
a `layout.set` applies the decisions of the switch (tiling needs `wm.window_actions`).
