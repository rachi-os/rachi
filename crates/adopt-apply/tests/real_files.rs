//! The same move on a real directory: bytes, mode and owner as the system
//! keeps them.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use adopt_apply::Record;
use rachi_host::RealHost;
use rachi_paths::SystemPaths;
use rachi_snap::Timestamp;
use tempfile::TempDir;

fn moment() -> Timestamp {
    Timestamp::from_civil(2026, 12, 10, 4, 32, 29).unwrap()
}

#[test]
fn a_config_moves_on_disk_with_its_bytes_mode_and_owner() {
    let root = TempDir::new().unwrap();
    let home = root.path().join("home/alice");
    let config = home.join(".config/niri");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("config.kdl"), "real bytes\n").unwrap();
    fs::set_permissions(config.join("config.kdl"), fs::Permissions::from_mode(0o640)).unwrap();
    let owner = fs::metadata(&config).unwrap();
    if !(1000..60_000).contains(&owner.uid()) {
        return;
    }
    fs::create_dir_all(root.path().join("etc")).unwrap();
    let passwd = format!(
        "alice:x:{}:{}::{}:/bin/bash\n",
        owner.uid(),
        owner.gid(),
        home.display()
    );
    fs::write(root.path().join("etc/passwd"), passwd).unwrap();

    let paths = SystemPaths::new(root.path());
    let mut host = RealHost;
    let record = Record::create(
        &mut host,
        &paths,
        "20261210T043229Z",
        &serde_json::json!({}),
    )
    .unwrap();
    let moved = record
        .move_user_configs(&mut host, &paths, 2, &[".config/niri".to_owned()], moment)
        .unwrap();

    let aside = home.join(".local/share/rachi/adopt-20261210T043229Z/.config/niri");
    assert!(!config.exists());
    assert_eq!(fs::read(aside.join("config.kdl")).unwrap(), b"real bytes\n");
    let kept = fs::metadata(aside.join("config.kdl")).unwrap();
    assert_eq!(kept.permissions().mode() & 0o777, 0o640);
    assert_eq!((kept.uid(), kept.gid()), (owner.uid(), owner.gid()));
    let parent = fs::metadata(aside.parent().unwrap()).unwrap();
    assert_eq!((parent.uid(), parent.gid()), (owner.uid(), owner.gid()));
    assert_eq!(moved.len(), 1);
}
