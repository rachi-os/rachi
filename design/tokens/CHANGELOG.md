# Token contract changelog

One line per change of the token space: date, contract number, operation
(`add|rename|expand|convert|merge|drop|semantic`), keys, reason. Adding a key does not raise the contract number
but still gets a line. The number itself is in [contract.json](contract.json), renames in
[aliases.json](aliases.json).

| Date | Contract | Operation | Keys | Reason |
|---|---|---|---|---|
| 2026-12-16 | 1 | add | `opacity.bar` | D-005: the bar background is `bg.base` at 90 % |
| 2026-12-16 | 1 | add | `component.barPanel.height.{s,m,l}`, `component.barPanel.textSize.{s,m,l}` | D-005: the bar's size pairs 28/12, 32/13, 40/15 |
| 2026-12-16 | 1 | add | `component.barPanel.{padding,paddingTight,gap,islandGap,zoneGap,radius,floatingInset}`, `component.barPanel.border.width` | D-006: the geometry of the bar on the 4 px grid |
| 2026-12-16 | 1 | add | `component.icon.size.{s,m,l}` | D-003: icons are drawn at 16, 20 and 24 |
