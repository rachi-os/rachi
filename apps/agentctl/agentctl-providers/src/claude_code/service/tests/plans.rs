//! Ports of the conversation tests: kept running, the status file, expired logins.

use super::*;
use agentctl_core::policy::Action;

// test_chosen_session_resumes_after_reset
#[test]
fn chosen_session_resumes_after_reset() {
    let mut rig = Rig::new();
    let stop = serde_json::json!({
        "type": "assistant", "uuid": "e1", "timestamp": ago_minutes(60),
        "isApiErrorMessage": true, "error": "rate_limit",
        "message": {"model": "<synthetic>", "content": [{"type": "text",
            "text": "You've hit your session limit · resets 2am (Asia/Bangkok)"}]},
    });
    let sid = rig.write_session("bg", &[stop]);
    rig.api.set_usage("bob", 100.0, 40.0);
    rig.service.collect(None, true).unwrap();
    assert!(
        rig.service
            .resume_after_reset(&sid[..8], true, None)
            .unwrap()
            .queued
    );
    rig.service.tick().unwrap(); // auto_switch is off and bob is still full: keep waiting
    assert!(rig.rec.runs().is_empty());
    rig.api.set_usage("bob", 5.0, 40.0);
    rig.service.collect(None, true).unwrap();
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs()[0].last().unwrap(), &resume_line(&sid));
    assert!(rig.service.store().state().unwrap()["resumeQueue"][&sid].is_object()); // kept running
    assert!(rig.rec.sent().contains(&(
        "Claude: conversation continued".to_string(),
        "'demo' - there is room under the limit again".to_string()
    )));
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs().len(), 1); // the same stop is continued once

    // It runs, then hits the limit again: wait for room, continue, and so on in a circle.
    let again = serde_json::json!({
        "type": "assistant", "uuid": "e2", "timestamp": ago_minutes(30),
        "isApiErrorMessage": true, "error": "rate_limit",
        "message": {"model": "<synthetic>", "content": [{"type": "text",
            "text": "You've hit your session limit · resets 2am (Asia/Bangkok)"}]},
    });
    rig.write_session("bg", &[again]);
    rig.api.set_usage("bob", 100.0, 40.0);
    rig.service.collect(None, true).unwrap();
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs().len(), 1);
    rig.api.set_usage("bob", 5.0, 40.0);
    rig.service.collect(None, true).unwrap();
    rig.service.tick().unwrap();
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs().len(), 2);
}

// test_watched_session_is_left_alone_while_it_works
#[test]
fn watched_session_is_left_alone_while_it_works() {
    let mut rig = Rig::new();
    let sid = rig.write_session("bg", &[]);
    rig.service.resume_after_reset(&sid, true, None).unwrap();
    rig.service.tick().unwrap(); // chosen while idle without a limit: continued once
    assert_eq!(rig.rec.runs().len(), 1);
    rig.service.tick().unwrap(); // finished without a limit since: nothing to resume
    assert_eq!(rig.rec.runs().len(), 1);
    assert!(rig.service.store().state().unwrap()["resumeQueue"][&sid].is_object());
}

// test_status_file_lists_sessions
#[test]
fn status_file_lists_sessions() {
    let mut rig = Rig::new();
    let sid = rig.write_session("bg", &[limit_entry()]);
    rig.service.resume_after_reset(&sid, true, None).unwrap();
    let status = rig.status_file();
    assert_eq!(status["sessions"][0]["queued"], true);
    assert_eq!(status["resumeQueue"][0]["sessionId"], sid.as_str());
}

// test_expired_login_marks_account_switches_back_and_continues
#[test]
fn expired_login_marks_account_switches_back_and_continues() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.write_session("bg", &[login_stop_now()]);
    let decision = rig.service.tick().unwrap().unwrap();
    let bob = rig.account("bob");
    assert!(
        bob.login_expired
            .unwrap()
            .reason
            .starts_with("conversation stopped")
    );
    assert_eq!(rig.rec.asked_titles(), ["Claude: login expired"]);
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target.unwrap().name(), "alice");
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-alice-1");
    assert!(
        rig.rec
            .runs()
            .last()
            .unwrap()
            .last()
            .unwrap()
            .starts_with(&format!("claude --bg --resume {SESSION_ID}"))
    );
    // Neither the flag nor the continuation repeats for the same stop.
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs().len(), 1);
    assert_eq!(rig.rec.asked.lock().unwrap().len(), 1);
    // A signed-out account is not switched back to while it stays marked.
    rig.service.use_account("bob", "manually").unwrap();
    let again = rig.service.tick().unwrap().unwrap();
    assert_eq!(again.target.unwrap().name(), "alice");
}

// test_new_login_clears_the_mark
#[test]
fn new_login_clears_the_mark() {
    let mut rig = Rig::new();
    rig.write_session("bg", &[login_stop_now()]);
    rig.service.tick().unwrap(); // auto_switch is off: only the mark and the notice
    assert!(rig.account("bob").login_expired.is_some());
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-bob-1");
    rig.claude.sign_in("bob", "2", FAR); // the person signed in again
    rig.service.tick().unwrap();
    assert!(rig.account("bob").login_expired.is_none());
    assert_eq!(rig.rec.asked.lock().unwrap().len(), 1); // the old stop does not mark it again
}

// test_older_live_login_does_not_replace_newer_stored
#[test]
fn older_live_login_does_not_replace_newer_stored() {
    let mut rig = Rig::new();
    rig.claude.sign_in("bob", "0", 1000);
    rig.service.sync_active().unwrap();
    let stored = rig
        .service
        .store()
        .load_login(&rig.key, &id("bob"))
        .unwrap();
    assert_eq!(stored["claudeAiOauth"]["accessToken"], "sk-ant-oat-bob-1");
}
