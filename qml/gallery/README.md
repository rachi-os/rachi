# rachi-ui-gallery: skeleton

The first skeleton of the gallery of `Rachi.Ui` (spec 17.2): it lists its pages; the pages themselves are files under
`pages/` that the tests load and snapshot, the root does not show them yet. QML only;
the application around it (cxx-qt, spec 17.2) and the content of each page come with the components. No design is
decided here: one column of text, every colour, size and gap a token of `Theme`, every sentence a text of `I18n`.

| File | Holds |
|---|---|
| `Gallery.qml` | the root (an `Rtl`): the title, the number of pages, one line per page |
| `GalleryPages.qml` | the list of pages: one per component of `Rachi.Ui` (the types of [qmldir](../Rachi/Ui/qmldir) that are not singletons), with its page file. Today: `Rtl` (no page, it draws nothing), `Icon`, `BarPanel`, `LiveIsland`, `Badge` |
| `pages/IconPage.qml` | `Icon`: the set at the three sizes, the tones, directional icons, a name the set lacks |
| `pages/LiveIslandPage.qml` | `LiveIsland` (D-007): a bar of black islands and one of them open in its place, the centre or the end group, each with one of its own sections; the sections are placeholders |
| `pages/IslandTogglePage.qml` | `IslandToggle` (D-007): the switch of a section of the island, off and on, on the black of the island; a press turns the one pressed. No snapshot yet |
| `pages/IslandLevelPage.qml` | `IslandLevel` (D-007): the level of a section of the island, led by an icon and by a name, empty, half and full; a press or a drag moves the one touched. No snapshot yet |
| `pages/BadgePage.qml` | `Badge`: every tone at both sizes with a number below, at and above the limit, a hidden zero, the dots, the mark at the end of a row and on an icon |
| `pages/BarPanelPage.qml`, `pages/BarDemo.qml` | `BarPanel`: the three shapes with stand-in modules of D-006 at rest and busy, the sizes, bottom, widths too small for everything, the refused vertical bar; over a backdrop that stands for the wallpaper (its colours are the only literals) |
| `fixtures/theme/Theme-<scheme>.json` | the base theme built from `design/tokens`; `crates/rachi-theme` keeps it equal to the build |
| `SnapshotCase.qml` | the list of review snapshots (17.2 view 2): which page in which scheme, effect level, backdrop and direction |
| `tst_snapshots.qml` | the test over that list: every page is drawn and grabbed, nothing is written, nothing compared |
| `export-snapshots.qml` | the same list with `write`: run by [scripts/design-export.sh](../../scripts/design-export.sh) (`mise run design:export`), which puts the pictures into `design/exports/<Component>/<id>.png` (not kept by the repository) |
| `i18n/<locale>/gallery.ftl` | the texts, `en` and `ru` |
| `fixtures/<lang>.json` | the catalogs the tests fill `I18n` with, built of the `.ftl`; not edited by hand |
| `tst_gallery.qml` | the test, run offscreen by [scripts/qmltest.sh](../../scripts/qmltest.sh) |

A new component gets a line in `GalleryPages.qml` and a page; `tst_gallery.qml` fails while the list and `qmldir`
differ or a page does not load.

After a change of the `.ftl`:

    cargo run -q -p rachi -- i18n build --dir qml/gallery/i18n --out qml/gallery/fixtures

`tools/rachi/tests/i18n.rs` fails while the fixtures are not what the catalogs build.

## Check

    scripts/qmltest.sh qml/gallery
    cargo nextest run -p rachi --test i18n
