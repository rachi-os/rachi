# rachi-ui-gallery: skeleton

The first skeleton of the gallery of `Rachi.Ui` (spec 17.2): it lists its pages and draws nothing else. QML only;
the application around it (cxx-qt, spec 17.2) and the content of each page come with the components. No design is
decided here: one column of text, every colour, size and gap a token of `Theme`, every sentence a text of `I18n`.

| File | Holds |
|---|---|
| `Gallery.qml` | the root (an `Rtl`): the title, the number of pages, one line per page |
| `GalleryPages.qml` | the list of pages: one per component of `Rachi.Ui` (the types of [qmldir](../Rachi/Ui/qmldir) that are not interface singletons). Today: `Rtl` |
| `i18n/<locale>/gallery.ftl` | the texts, `en` and `ru` |
| `fixtures/<lang>.json` | the catalogs the tests fill `I18n` with, built of the `.ftl`; not edited by hand |
| `tst_gallery.qml` | the test, run offscreen by [scripts/qmltest.sh](../../scripts/qmltest.sh) |

A new component gets a line in `GalleryPages.qml`; `tst_gallery.qml` fails while the list and `qmldir` differ.

After a change of the `.ftl`:

    cargo run -q -p rachi -- i18n build --dir qml/gallery/i18n --out qml/gallery/fixtures

`tools/rachi/tests/i18n.rs` fails while the fixtures are not what the catalogs build.

## Check

    scripts/qmltest.sh qml/gallery
    cargo nextest run -p rachi --test i18n
