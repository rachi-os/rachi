//! What the service reaches outside through: running a plan and telling the person.
//! The real ones belong to the binary (the daemon runs steps, shows notifications);
//! tests play them.

use rachi_agent::AgentError;

use crate::claude_code::sessions::Step;

/// Runs the steps of a plan one after another; the first failure stops it.
pub trait PlanRunner: Send {
    fn run(&self, steps: &[Step]) -> Result<(), AgentError>;
}

impl<F> PlanRunner for F
where
    F: Fn(&[Step]) -> Result<(), AgentError> + Send,
{
    fn run(&self, steps: &[Step]) -> Result<(), AgentError> {
        self(steps)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Normal,
    Critical,
}

/// What a notification button leads to. The notifier hands it back through
/// `Service::follow_up` when the person chooses; the service keeps no callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Followup {
    /// Restart this conversation under the new login.
    Continue(String),
    /// Open a terminal to sign in again.
    SignIn,
}

/// A notification with buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub title: String,
    pub body: String,
    /// `(id, label)` of every button.
    pub actions: Vec<(String, String)>,
    pub followup: Followup,
}

/// Tells the person. A notifier that cannot show anything does nothing.
pub trait Notifier: Send {
    fn send(&self, title: &str, body: &str, urgency: Urgency);

    /// Shows the buttons; when one is pressed the notifier calls `Service::follow_up`.
    fn ask(&self, ask: Ask);
}
