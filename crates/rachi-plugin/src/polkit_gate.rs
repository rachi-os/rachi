//! The gate of the system bus: a plugin service gets only the polkit actions its manifest declares.
//!
//! [`GatedAuthority`] wraps an [`Authority`]. For a caller that is a plugin service (the bus says the
//! pid, [`Admission`] says the plugin) the action must be in the plugin's generated list *before* polkit
//! is asked; else `auth.required` (code 3) with `details.plugin` and `details.right` (`polkit:<action>`),
//! journaled with the same journal as the ipc denials. Any other caller goes straight to polkit.
//!
//! It lives here, not in `rachi-dbus`: the allowlist, the identity and the journal are this crate's, and
//! the privileged services that do not know plugins keep a smaller dependency tree.

use rachi_agent::AgentError;
use rachi_dbus::callers::Callers;
use rachi_dbus::polkit::{Answer, Authority, Question};

use crate::admission::Admission;
use crate::gate::Right;
use crate::identity::Resolver;

pub struct GatedAuthority<A, C, R: Resolver> {
    inner: A,
    callers: C,
    admission: Admission<R>,
}

impl<A, C, R: Resolver> GatedAuthority<A, C, R> {
    pub fn new(inner: A, callers: C, admission: Admission<R>) -> Self {
        Self {
            inner,
            callers,
            admission,
        }
    }
}

impl<A, C, R> Authority for GatedAuthority<A, C, R>
where
    A: Authority + Sync,
    C: Callers + Sync,
    R: Resolver + Send + Sync,
{
    async fn check(&self, question: &Question) -> Result<Answer, AgentError> {
        let pid = self.callers.pid_of(&question.caller).await?;
        self.admission
            .admit(pid, &Right::Polkit(question.action.clone()))?;
        self.inner.check(question).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    use rachi_dbus::polkit::FakeAuthority;

    use super::*;
    use crate::admission::PluginPlace;
    use crate::denials::{self, DenialJournal};
    use crate::receipt::{self, Receipt};

    const ACTION: &str = "org.rachi.test.plugin";
    const PLUGIN_PID: u32 = 10;
    const USER_PID: u32 = 20;

    struct FakeResolver;

    impl Resolver for FakeResolver {
        fn cgroup_of(&self, pid: u32) -> Option<String> {
            match pid {
                PLUGIN_PID => Some("0::/app.slice/rachi-plugin@clock.service\n".to_owned()),
                USER_PID => Some("0::/user.slice/session-1.scope\n".to_owned()),
                _ => None,
            }
        }
    }

    struct FakeCallers(HashMap<&'static str, u32>);

    impl Callers for FakeCallers {
        async fn pid_of(&self, caller: &str) -> Result<u32, AgentError> {
            self.0
                .get(caller)
                .copied()
                .ok_or_else(|| AgentError::internal("unknown caller"))
        }
    }

    fn install_clock(root: &Path, permissions: &str) -> PluginPlace {
        let plugins_dir = root.join("plugins");
        let receipts_dir = root.join("receipts");
        let directory = plugins_dir.join("clock");
        fs::create_dir_all(&directory).unwrap();
        fs::create_dir_all(&receipts_dir).unwrap();
        let manifest = format!(
            r#"{{"schemaVersion":1,"id":"clock","version":"1.0.0","api":"1","kinds":[],"permissions":{permissions}}}"#
        );
        fs::write(directory.join("manifest.json"), manifest).unwrap();
        let receipt = Receipt::of_directory("clock", "1.0.0", &directory, vec![]).unwrap();
        receipt::write(&receipts_dir, &receipt).unwrap();
        PluginPlace {
            plugins_dir,
            receipts_dir,
        }
    }

    fn gated(
        root: &Path,
        permissions: &str,
        answer: Answer,
    ) -> GatedAuthority<FakeAuthority, FakeCallers, FakeResolver> {
        let callers = FakeCallers(HashMap::from([(":1.1", PLUGIN_PID), (":1.2", USER_PID)]));
        let journal = DenialJournal::new(root.join("denials.json"));
        let admission = Admission::new(
            FakeResolver,
            vec![install_clock(root, permissions)],
            journal,
        );
        GatedAuthority::new(FakeAuthority::answering(answer), callers, admission)
    }

    #[test]
    fn gated_authority_denies_undeclared_action_with_code_3() {
        let root = tempfile::tempdir().unwrap();
        let authority = gated(root.path(), r#"{"polkit":[]}"#, Answer::Allowed);
        let question = Question::new(":1.1", ACTION, false);
        let error = zbus::block_on(authority.check(&question)).unwrap_err();
        assert_eq!(error.id(), "auth.required");
        assert_eq!(error.code(), rachi_agent::ExitCode::AuthRequired);
        assert_eq!(error.details()["plugin"], "clock");
        assert_eq!(error.details()["right"], format!("polkit:{ACTION}"));
        assert!(
            authority.inner.asked().is_empty(),
            "polkit must not be asked"
        );
        let journal = denials::read(&root.path().join("denials.json"));
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].plugin, "clock");
        assert_eq!(journal[0].right, format!("polkit:{ACTION}"));
    }

    #[test]
    fn a_caller_that_is_gone_is_refused_with_code_3() {
        let root = tempfile::tempdir().unwrap();
        let permissions = format!(r#"{{"polkit":["{ACTION}"]}}"#);
        let mut authority = gated(root.path(), &permissions, Answer::Allowed);
        authority.callers.0.insert(":1.3", 30);
        let question = Question::new(":1.3", ACTION, false);
        let error = zbus::block_on(authority.check(&question)).unwrap_err();
        assert_eq!(error.id(), "auth.required");
        assert_eq!(error.details()["right"], format!("polkit:{ACTION}"));
        assert!(
            authority.inner.asked().is_empty(),
            "polkit must not be asked"
        );
    }

    #[test]
    fn declared_action_reaches_polkit() {
        let root = tempfile::tempdir().unwrap();
        let permissions = format!(r#"{{"polkit":["{ACTION}"]}}"#);
        let authority = gated(root.path(), &permissions, Answer::Refused);
        let from_plugin = Question::new(":1.1", ACTION, false);
        let from_user = Question::new(":1.2", "org.rachi.other", true);
        assert_eq!(
            zbus::block_on(authority.check(&from_plugin)).unwrap(),
            Answer::Refused
        );
        assert_eq!(
            zbus::block_on(authority.check(&from_user)).unwrap(),
            Answer::Refused
        );
        assert_eq!(authority.inner.asked(), [from_plugin, from_user]);
        assert!(denials::read(&root.path().join("denials.json")).is_empty());
    }
}
