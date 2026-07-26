use crossterm::event::{KeyCode, KeyEvent};
use tokio::sync::mpsc;

use crate::action::Action;
use crate::log;
use crate::rabbit::mgmt::MgmtClient;
use crate::views::View;

/// Connection state shown in the status bar. `Connecting` is the startup state
/// before the first `overview` round-trips.
#[derive(Debug, Clone)]
pub enum ConnectionStatus {
    Connecting,
    Connected(String),    // rabbitmq_version
    Disconnected(String), // human-readable reason
}

/// All UI state, owned on the main task. Background tasks never touch this — they
/// send `Action`s back over `action_tx` (D1: message-passing, no shared state).
pub struct App {
    view: View,
    connection: ConnectionStatus,
    status_message: Option<String>,
    should_quit: bool,
    mgmt: MgmtClient,
    action_tx: mpsc::Sender<Action>,
}

impl App {
    pub fn new(mgmt: MgmtClient, action_tx: mpsc::Sender<Action>) -> Self {
        Self {
            view: View::Queues,
            connection: ConnectionStatus::Connecting,
            status_message: None,
            should_quit: false,
            mgmt,
            action_tx,
        }
    }

    // --- read accessors for the UI ---

    pub fn view(&self) -> View {
        self.view
    }

    pub fn connection(&self) -> &ConnectionStatus {
        &self.connection
    }

    pub fn status_message(&self) -> Option<&str> {
        self.status_message.as_deref()
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    // --- synchronous event handlers (never .await) ---

    /// Pure, synchronous key handling. Network work is triggered via `request_*`
    /// spawners, never awaited here (PLAN.md §4.2).
    pub fn handle_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('r') => self.request_refresh(),
            _ => {}
        }
    }

    /// Apply one action to state. Also synchronous — results already arrived.
    pub fn handle_action(&mut self, action: Action) {
        match action {
            Action::Quit => self.should_quit = true,
            Action::Refresh => self.request_refresh(),
            Action::SwitchView(view) => self.view = view,
            Action::QueuesLoaded(_queues) => {
                // Phase C stores these into a TableState-backed list.
            }
            Action::Connected { version } => {
                self.connection = ConnectionStatus::Connected(version);
            }
            Action::Disconnected(reason) => {
                self.connection = ConnectionStatus::Disconnected(reason);
            }
            Action::Success(message) => self.status_message = Some(message),
            Action::Error(message) => self.status_message = Some(message),
        }
    }

    // --- request spawners (clone-then-spawn, D8) ---

    /// Called by the 5-second ticker and by `r`. Phase B refreshes the overview;
    /// Phase C also reloads the queues table here.
    pub fn request_refresh(&self) {
        self.request_overview();
    }

    /// Fetch the broker overview off the UI task and report the outcome as one
    /// `Action`. Clones `mgmt` + `action_tx` before spawning so nothing borrows
    /// `self` into the task (PLAN.md §2/§4.3).
    pub fn request_overview(&self) {
        let mgmt = self.mgmt.clone();
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match mgmt.overview().await {
                Ok(overview) => Action::Connected {
                    version: overview.rabbitmq_version,
                },
                Err(error) => {
                    log::line(&format!("overview failed: {error}"));
                    Action::Disconnected(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent};
    use tokio::sync::mpsc;

    fn test_app() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        App::new(mgmt, tx)
    }

    #[test]
    fn starts_connecting_on_the_queues_view() {
        let app = test_app();
        assert_eq!(app.view(), View::Queues);
        assert!(matches!(app.connection(), ConnectionStatus::Connecting));
        assert!(!app.should_quit());
    }

    #[test]
    fn q_quits() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        assert!(app.should_quit());
    }

    #[test]
    fn esc_quits() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(app.should_quit());
    }

    #[test]
    fn connected_action_records_the_version() {
        let mut app = test_app();
        app.handle_action(Action::Connected {
            version: "4.0.5".into(),
        });
        match app.connection() {
            ConnectionStatus::Connected(version) => assert_eq!(version, "4.0.5"),
            other => panic!("expected Connected, got {other:?}"),
        }
    }

    #[test]
    fn disconnected_action_records_the_reason() {
        let mut app = test_app();
        app.handle_action(Action::Disconnected("connection refused".into()));
        match app.connection() {
            ConnectionStatus::Disconnected(reason) => assert_eq!(reason, "connection refused"),
            other => panic!("expected Disconnected, got {other:?}"),
        }
    }

    #[test]
    fn error_action_sets_the_status_message() {
        let mut app = test_app();
        app.handle_action(Action::Error("boom".into()));
        assert_eq!(app.status_message(), Some("boom"));
    }
}
