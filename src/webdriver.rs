//! WebDriver automation state, behind the `webdriver` feature.
//!
//! Servo runs the protocol server and answers everything that is about a
//! *document* — scripts, elements, cookies. What it cannot answer is anything
//! about windows and tabs, because it does not know how this browser arranges
//! them; `App::handle_webdriver_command` answers those and forwards the rest
//! into the engine.
//!
//! Waiting for a navigation to finish is the engine's job: the client registers
//! a load-status sender with it, and the browser only starts the navigation.
//!
//! Every new session waits here, for the user to allow it. The server
//! listens on all network interfaces, so a client may not even be on this
//! computer. Servo asks the embedder which tab a new session should drive, and
//! only when a session starts; that question is held until the user answers.

use astrolabe_webview::{WebDriverCommandMsg, WebViewId};

/// The WebDriver server and the sessions waiting to start.
pub struct WebDriver {
    commands: astrolabe_webview::webdriver::WebDriverCommands,
    /// New sessions waiting for the user's approval.
    sessions: SessionGate<Option<WebViewId>>,
}

/// Holds a new session until the user allows or denies it.
///
/// `T` is what an allowed session is handed: the tab it will drive.
pub struct SessionGate<T> {
    /// Answers the waiting session. Dropping it unanswered fails the session.
    pending: Option<Box<dyn FnOnce(T)>>,
}

impl<T> Default for SessionGate<T> {
    fn default() -> Self {
        Self { pending: None }
    }
}

impl<T> SessionGate<T> {
    /// Hold a new session; `answer` lets it start once the user allows it.
    pub fn hold(&mut self, answer: impl FnOnce(T) + 'static) {
        self.pending = Some(Box::new(answer));
    }

    /// Whether a session is waiting for the user.
    pub fn is_waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Let the waiting session start with `value`.
    pub fn allow(&mut self, value: T) {
        if let Some(answer) = self.pending.take() {
            answer(value);
        }
    }

    /// Fail the waiting session.
    ///
    /// Servo has already created the session it asked about and keeps it,
    /// unusable, so it refuses every new session until the browser restarts.
    pub fn deny(&mut self) {
        self.pending = None;
    }
}

impl WebDriver {
    /// Starts the server on `port`, or returns `None` if it cannot start.
    ///
    /// The engine must already be running: the server borrows its waker and the
    /// preferences it resets sessions to.
    pub fn start(port: u16) -> Option<Self> {
        let commands = astrolabe_webview::webdriver::start_webdriver(port)?;
        tracing::info!("WebDriver server listening on port {port}");
        Some(Self {
            commands,
            sessions: SessionGate::default(),
        })
    }

    /// New sessions waiting for the user's approval.
    pub fn sessions(&mut self) -> &mut SessionGate<Option<WebViewId>> {
        &mut self.sessions
    }

    /// Whether a new session is waiting for the user's approval.
    pub fn awaits_approval(&self) -> bool {
        self.sessions.is_waiting()
    }

    /// Takes the next pending command, or `None` when the queue is empty.
    pub fn next_command(&self) -> Option<WebDriverCommandMsg> {
        self.commands.try_recv()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A gate holding one session, and the value it was answered with, if any.
    fn gate_with_waiting_session() -> (SessionGate<u32>, Rc<Cell<Option<u32>>>) {
        let answered = Rc::new(Cell::new(None));
        let mut gate = SessionGate::default();
        let seen = Rc::clone(&answered);
        gate.hold(move |value| seen.set(Some(value)));
        (gate, answered)
    }

    #[test]
    fn a_held_session_waits_for_the_user() {
        let (gate, answered) = gate_with_waiting_session();
        assert!(gate.is_waiting());
        assert_eq!(answered.get(), None);
    }

    #[test]
    fn an_allowed_session_is_answered() {
        let (mut gate, answered) = gate_with_waiting_session();
        gate.allow(7);
        assert_eq!(answered.get(), Some(7));
        assert!(!gate.is_waiting());
    }

    #[test]
    fn a_denied_session_is_never_answered() {
        let (mut gate, answered) = gate_with_waiting_session();
        gate.deny();
        assert_eq!(answered.get(), None);
        assert!(!gate.is_waiting());
    }

    #[test]
    fn a_session_is_answered_only_once() {
        let (mut gate, answered) = gate_with_waiting_session();
        gate.allow(1);
        gate.allow(2);
        assert_eq!(answered.get(), Some(1));
    }
}
