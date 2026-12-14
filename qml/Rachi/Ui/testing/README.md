# Rachi.Ui testing helpers

Test code for qmltest (17.2 view 1), not part of the `Rachi.Ui` module and never packaged:

- The module `qml/Rachi/Ui/qmldir` lists only its components; this directory has its own `qmldir`
  (`module Rachi.Ui.testing`), so `import Rachi.Ui` does not see it and a packaging step that installs the
  files named in the module `qmldir` does not carry it. `rachi-dev qml-lint` also refuses an import of it from
  a `Rachi.Ui` file and applies none of the `Rachi.Ui` rules to this directory (only `qmllint`).
- `GeometryCase` (a `TestCase`): `assertNotTruncated(text)`, `assertInside(item, parent)`,
  `assertNoOverlap(first, second)`, `assertHitTarget(item, 24|44)`. The checks themselves are the functions of
  `checks.js` that return a reason (`""` when fine); `geometry.js` holds the rectangle arithmetic.
- `MatrixCase` (a `GeometryCase`): `runMatrix(states, sizes, check)` runs `check(entry)` for state x size x
  scale 1/1.5/2 x pair `ru-ltr`, `en-ltr`, `en-XA-ltr`, `en-rtl`, `ar-XB-rtl`. It sets the state and
  `subject.size`, `i18n.language`/`catalog` (from `catalogs`), `host.scaleFactor` and `host.mirrored`. A case
  the host cannot take (no `scaleFactor`, no `mirrored`, no catalog for the language) is listed in `skipped`
  and reported by one warning per reason; it is never run as if applied. `Rachi.Ui.Rtl` provides `mirrored`, so
  a host that is an `Rtl` runs the RTL cases (`qml/tests/tst_rtl.qml`); `scaleFactor` stays the host's to add.
