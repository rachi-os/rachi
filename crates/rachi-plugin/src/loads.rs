//! What the shell needs to load plugins (05.3): the key of the revisions it has seen and the QML files
//! a manifest names. The decisions stay here; the QML host only runs them.

use crate::manifest::Manifest;
use crate::revision::PlaceState;

/// A number that differs whenever the revision of a place, or whether the place can be trusted,
/// differs. It is only compared for equality, between two runs of the same binary, but it is stable
/// across processes (FNV-1a over a text), unlike the standard hasher.
pub fn revision_key(places: &[PlaceState]) -> u64 {
    let text: String = places
        .iter()
        .map(|place| match place {
            PlaceState::Absent => "-".to_owned(),
            PlaceState::Known(revision) => revision.revision.to_string(),
            PlaceState::Unknown(_) => "?".to_owned(),
        })
        .collect::<Vec<_>>()
        .join("|");
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The extension points of a manifest that have a QML file, as `(point, file relative to the plugin)`,
/// in the order of the table of 05.3.
pub fn qml_entries(manifest: &Manifest) -> Vec<(&'static str, &str)> {
    let points = &manifest.entry_points;
    [
        ("bar-widget", points.bar_widget.as_deref()),
        ("desktop-widget", points.desktop_widget.as_deref()),
        ("launcher-provider", points.launcher_provider.as_deref()),
        ("settings-page", points.settings_page.as_deref()),
    ]
    .into_iter()
    .filter_map(|(point, file)| file.map(|file| (point, file)))
    .collect()
}
