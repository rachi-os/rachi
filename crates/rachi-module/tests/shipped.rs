//! The manifests a distribution ships are sound and lie under their names.

use std::fs;
use std::path::Path;

use rachi_module::manifest::Manifest;

#[test]
fn every_shipped_manifest_is_sound_and_in_its_place() {
    let modules =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../distributions/arch/packaging/modules");
    let mut addresses = Vec::new();
    for kind_entry in fs::read_dir(&modules).unwrap() {
        let kind_dir = kind_entry.unwrap().path();
        if !kind_dir.is_dir() {
            continue;
        }
        let kind = kind_dir.file_name().unwrap().to_str().unwrap().to_owned();
        for entry in fs::read_dir(&kind_dir).unwrap() {
            let path = entry.unwrap().path();
            let manifest = Manifest::parse(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(manifest.check(), [], "{}", path.display());
            let name = path.file_stem().unwrap().to_str().unwrap();
            assert_eq!(manifest.address(), format!("{kind}.{name}"));
            addresses.push(manifest.address());
        }
    }
    addresses.sort();
    assert_eq!(
        addresses,
        [
            "pkg.flatpak",
            "pkg.mise",
            "pkg.oci",
            "shell.rachi",
            "wm.niri"
        ]
    );
}
