# D-005. Bar text size and background opacity

## Status
Accepted. Refines D-001, which called the bar "dense opaque" and left its default opacity open.

## Date
2026-12-16

## Question
Two values the shell cannot be drawn without: how large the text on the bar is, and how much of the wallpaper shows through it.

## Options

**Text.** 12 px on a 28 px bar, 13 px on a 32 px bar, 15 px on a 40 px bar.

**Background.** `bg.base` at 100, 90, 80 or 65 %, with or without blur underneath.

They were compared on a live mockup at true size, in both themes, over light, dark and busy wallpaper.

## Decision
- Text on the bar is **13 px** (`type.size.body`), and the bar is **32 px** high.
- The background is `bg.base` at **90 %**, **without blur**.
- At the `reduced` and `none` effect levels the background is fully opaque.

## Rationale
13 px is the base size of the whole interface (D-002), so the bar reads as part of the same system as the windows under it.

The opacity is set by the worst case, not by taste. Contrast was computed over pure white and pure black, which bound any wallpaper:

| Opacity | Lowest contrast of `fg.muted`, dark | light |
|---|---|---|
| 100 % | 6.4 | 6.1 |
| 90 % | 5.1 | 4.8 |
| 85 % | 4.3, fails AA | 4.3, fails AA |

87 % is the lowest value at which every text role holds 4.5:1 in both themes; 90 % leaves a margin.

Blur does not change that bound: an evenly white wallpaper stays white when blurred. It would cost GPU time on a surface that is always visible, so it stays on layers that come and go.

## Consequences
- The bar's `size` setting maps to the compared pairs: `s` is 28 px with 12 px text, `m` is the default above, `l` is 40 px with 15 px text.
- The bound is checked automatically: every text role on the bar background at its token opacity, over white and over black, holds 4.5:1 in both themes.
- The bound holds for `bg.base`. On `bg.raised` the muted text needs 93 %, so a bar on that surface needs its own value.
- A user may choose a lower opacity in the bar settings; that is their choice, not the default.

## Open questions
1. The values for the `floating`, `islands` and `blobs` archetypes, to be settled when those are designed.
