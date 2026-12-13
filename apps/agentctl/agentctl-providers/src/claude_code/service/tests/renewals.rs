//! Ports of the renewal tests: inactive logins are refreshed in a throwaway folder.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use super::*;

fn edit_credentials(folder: &Path, change: impl Fn(&mut serde_json::Value)) -> String {
    let file = folder.join(".credentials.json");
    let mut creds = read_json(&file);
    change(&mut creds["claudeAiOauth"]);
    fs::write(file, creds.to_string()).unwrap();
    String::new()
}

// test_renew_refreshes_inactive_logins_only
#[test]
fn renew_refreshes_inactive_logins_only() {
    let seen: Arc<Mutex<Vec<(String, i64)>>> = Arc::default();
    let record = seen.clone();
    let mut rig = Rig::with_renewer(Box::new(move |folder: &Path| {
        let creds = read_json(&folder.join(".credentials.json"));
        record.lock().unwrap().push((
            creds["claudeAiOauth"]["accessToken"]
                .as_str()
                .unwrap()
                .to_string(),
            creds["claudeAiOauth"]["expiresAt"].as_i64().unwrap(),
        ));
        edit_credentials(folder, |oauth| {
            oauth["accessToken"] = "sk-ant-oat-alice-9".into();
            oauth["refreshToken"] = "sk-ant-ort-alice-9".into();
            oauth["expiresAt"] = 9_999_999_999_998_i64.into();
        })
    }));
    let live_before = fs::read_to_string(&rig.claude.credentials).unwrap();
    rig.policy("keep_logins_fresh = true\n");
    rig.service.tick().unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [("sk-ant-oat-alice-1".to_string(), 1)]
    );
    let stored = rig
        .service
        .store()
        .load_login(&rig.key, &id("alice"))
        .unwrap();
    assert_eq!(
        stored["claudeAiOauth"]["refreshToken"],
        "sk-ant-ort-alice-9"
    );
    assert_eq!(
        fs::read_to_string(&rig.claude.credentials).unwrap(),
        live_before
    );
    assert!(!rig.paths.runtime_dir.join("renew").exists());
    rig.service.tick().unwrap(); // not due again yet
    assert_eq!(seen.lock().unwrap().len(), 1);
    rig.service.use_account("alice", "manually").unwrap();
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-alice-9");
}

// test_renew_rejected_marks_account
#[test]
fn renew_rejected_marks_account() {
    let mut rig = Rig::with_renewer(Box::new(|folder: &Path| {
        edit_credentials(folder, |oauth| {
            oauth["accessToken"] = "".into();
            oauth["refreshToken"] = "".into();
            oauth["expiresAt"] = 0.into();
        })
    }));
    rig.policy("keep_logins_fresh = true\n");
    rig.service.tick().unwrap();
    assert_eq!(
        rig.account("alice").login_expired.unwrap().reason,
        "renewing the login failed"
    );
    assert!(rig.account("bob").login_expired.is_none());
    assert_eq!(rig.rec.asked_titles()[0], "Claude: login expired");
}

// test_disabled_account_is_not_renewed
#[test]
fn disabled_account_is_not_renewed() {
    let mut rig = Rig::new();
    rig.policy("keep_logins_fresh = true\n");
    rig.service.set_enabled("alice", false).unwrap();
    rig.service.tick().unwrap();
    assert!(!rig.meta_of("alice").contains_key("renewTriedAt"));
}
