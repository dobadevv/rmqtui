use crossterm::event::{KeyCode, KeyEvent};
use ratatui::widgets::TableState;
use tokio::sync::mpsc;

use crate::action::Action;
use crate::log;
use crate::rabbit::mgmt::MgmtClient;
use crate::rabbit::types::{Binding, Exchange, Queue};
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
    queues: Vec<Queue>,
    queues_table: TableState,
    exchanges: Vec<Exchange>,
    exchanges_table: TableState,
    bindings: Vec<Binding>,
    bindings_table: TableState,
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
            queues: Vec::new(),
            queues_table: TableState::default(),
            exchanges: Vec::new(),
            exchanges_table: TableState::default(),
            bindings: Vec::new(),
            bindings_table: TableState::default(),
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

    pub fn queues(&self) -> &[Queue] {
        &self.queues
    }

    pub fn exchanges(&self) -> &[Exchange] {
        &self.exchanges
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    pub fn filtered_exchanges(&self) -> Vec<&Exchange> {
        self.exchanges.iter().collect()
    }

    pub fn filtered_bindings(&self) -> Vec<&Binding> {
        self.bindings.iter().collect()
    }

    pub fn selected_queue_index(&self) -> Option<usize> {
        self.queues_table.selected()
    }

    /// Mutable selection/offset state for `render_stateful_widget`. Only the UI
    /// calls this, at draw time.
    pub fn queues_table_state(&mut self) -> &mut TableState {
        &mut self.queues_table
    }

    pub fn exchanges_table_state(&mut self) -> &mut TableState {
        &mut self.exchanges_table
    }

    pub fn bindings_table_state(&mut self) -> &mut TableState {
        &mut self.bindings_table
    }

    // --- synchronous event handlers (never .await) ---

    /// Pure, synchronous key handling. Network work is triggered via `request_*`
    /// spawners, never awaited here (PLAN.md §4.2).
    pub fn handle_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('r') => self.request_refresh(),
            KeyCode::Char('1') => self.switch_to(View::Queues),
            KeyCode::Char('2') => self.switch_to(View::Exchanges),
            KeyCode::Char('3') => self.switch_to(View::Bindings),
            KeyCode::Tab => self.switch_to(self.view.next()),
            KeyCode::Char('j') | KeyCode::Down => self.select_next(),
            KeyCode::Char('k') | KeyCode::Up => self.select_previous(),
            _ => {}
        }
    }

    /// Apply one action to state. Also synchronous — results already arrived.
    pub fn handle_action(&mut self, action: Action) {
        match action {
            Action::Quit => self.should_quit = true,
            Action::Refresh => self.request_refresh(),
            Action::SwitchView(view) => self.switch_to(view),
            Action::QueuesLoaded(queues) => {
                self.queues = queues;
                self.clamp_selection(View::Queues);
            }
            Action::ExchangesLoaded(exchanges) => {
                self.exchanges = exchanges;
                self.clamp_selection(View::Exchanges);
            }
            Action::BindingsLoaded(bindings) => {
                self.bindings = bindings;
                self.clamp_selection(View::Bindings);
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
        self.request_queues();
        self.request_exchanges();
        self.request_bindings();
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

    /// Reload the queues table off the UI task and report the outcome as one
    /// `Action`. Clones `mgmt` + `action_tx` before spawning (D8).
    pub fn request_queues(&self) {
        let mgmt = self.mgmt.clone();
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match mgmt.list_queues().await {
                Ok(queues) => Action::QueuesLoaded(queues),
                Err(error) => {
                    log::line(&format!("list_queues failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    /// Reload the exchanges table off the UI task and report the outcome as one
    /// `Action`. Clones `mgmt` + `action_tx` before spawning (D8).
    pub fn request_exchanges(&self) {
        let mgmt = self.mgmt.clone();
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match mgmt.list_exchanges().await {
                Ok(exchanges) => Action::ExchangesLoaded(exchanges),
                Err(error) => {
                    log::line(&format!("list_exchanges failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    /// Reload the bindings table off the UI task and report the outcome as one
    /// `Action`. Clones `mgmt` + `action_tx` before spawning (D8).
    pub fn request_bindings(&self) {
        let mgmt = self.mgmt.clone();
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match mgmt.list_bindings().await {
                Ok(bindings) => Action::BindingsLoaded(bindings),
                Err(error) => {
                    log::line(&format!("list_bindings failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn switch_to(&mut self, view: View) {
        self.view = view;
        self.clamp_selection(view);
    }

    fn current_len(&self) -> usize {
        self.row_count(self.view)
    }

    fn current_table_mut(&mut self) -> &mut TableState {
        match self.view {
            View::Queues => &mut self.queues_table,
            View::Exchanges => &mut self.exchanges_table,
            View::Bindings => &mut self.bindings_table,
        }
    }

    fn select_next(&mut self) {
        let len = self.current_len();
        select_next_in(self.current_table_mut(), len);
    }

    fn select_previous(&mut self) {
        let len = self.current_len();
        select_previous_in(self.current_table_mut(), len);
    }

    /// Keep `view`'s selection in range after a reload or filter change.
    fn clamp_selection(&mut self, view: View) {
        let len = self.row_count(view);
        let state = match view {
            View::Queues => &mut self.queues_table,
            View::Exchanges => &mut self.exchanges_table,
            View::Bindings => &mut self.bindings_table,
        };
        clamp_in(state, len);
    }

    /// Rows currently loaded for `view` (Task 6 makes this filter-aware).
    fn row_count(&self, view: View) -> usize {
        match view {
            View::Queues => self.queues.len(),
            View::Exchanges => self.exchanges.len(),
            View::Bindings => self.bindings.len(),
        }
    }
}

/// Clear the selection when empty, otherwise pin it inside `0..len`.
fn clamp_in(state: &mut TableState, len: usize) {
    if len == 0 {
        state.select(None);
    } else {
        let selected = state.selected().unwrap_or(0).min(len - 1);
        state.select(Some(selected));
    }
}

fn select_next_in(state: &mut TableState, len: usize) {
    if len == 0 {
        return;
    }
    let next = match state.selected() {
        Some(index) => (index + 1).min(len - 1),
        None => 0,
    };
    state.select(Some(next));
}

fn select_previous_in(state: &mut TableState, len: usize) {
    if len == 0 {
        return;
    }
    let previous = match state.selected() {
        Some(index) => index.saturating_sub(1),
        None => 0,
    };
    state.select(Some(previous));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::types::{Binding, Exchange, Queue};
    use crossterm::event::{KeyCode, KeyEvent};
    use tokio::sync::mpsc;

    fn test_app() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        App::new(mgmt, tx)
    }

    fn queue(name: &str) -> Queue {
        Queue {
            name: name.into(),
            vhost: "/".into(),
            messages_ready: 0,
            messages_unacknowledged: 0,
            consumers: 0,
            state: "running".into(),
        }
    }

    fn exchange(name: &str) -> Exchange {
        Exchange {
            name: name.into(),
            vhost: "/".into(),
            kind: "topic".into(),
            durable: true,
            auto_delete: false,
            internal: false,
            arguments: serde_json::Value::Null,
        }
    }

    fn binding(source: &str, destination: &str, routing_key: &str) -> Binding {
        Binding {
            source: source.into(),
            destination: destination.into(),
            destination_type: "queue".into(),
            routing_key: routing_key.into(),
            arguments: serde_json::Value::Null,
        }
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

    #[test]
    fn queues_loaded_stores_rows_and_selects_the_first() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("a"), queue("b")]));
        assert_eq!(app.queues().len(), 2);
        assert_eq!(app.selected_queue_index(), Some(0));
    }

    #[test]
    fn exchanges_loaded_stores_rows_and_selects_the_first() {
        let mut app = test_app();
        app.handle_action(Action::ExchangesLoaded(vec![
            exchange("amq.topic"),
            exchange("events"),
        ]));
        assert_eq!(app.filtered_exchanges().len(), 2);
        assert_eq!(app.exchanges_table_state().selected(), Some(0));
    }

    #[test]
    fn bindings_loaded_stores_rows_and_selects_the_first() {
        let mut app = test_app();
        app.handle_action(Action::BindingsLoaded(vec![binding("events", "orders", "o.*")]));
        assert_eq!(app.filtered_bindings().len(), 1);
        assert_eq!(app.bindings_table_state().selected(), Some(0));
    }

    #[test]
    fn number_keys_switch_views() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        assert_eq!(app.view(), View::Exchanges);
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        assert_eq!(app.view(), View::Bindings);
        app.handle_key(KeyEvent::from(KeyCode::Char('1')));
        assert_eq!(app.view(), View::Queues);
    }

    #[test]
    fn tab_cycles_through_the_three_views() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(app.view(), View::Exchanges);
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(app.view(), View::Bindings);
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(app.view(), View::Queues);
    }

    #[test]
    fn navigation_moves_the_current_views_selection() {
        let mut app = test_app();
        app.handle_action(Action::ExchangesLoaded(vec![exchange("a"), exchange("b")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        assert_eq!(app.exchanges_table_state().selected(), Some(1));
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        assert_eq!(app.exchanges_table_state().selected(), Some(0));
    }

    #[test]
    fn navigation_on_queues_still_works_after_refactor() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("a"), queue("b")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        assert_eq!(app.selected_queue_index(), Some(1));
    }

    #[test]
    fn j_and_down_move_the_selection_down_and_clamp_at_the_end() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("a"), queue("b")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        assert_eq!(app.selected_queue_index(), Some(1));
        app.handle_key(KeyEvent::from(KeyCode::Down));
        assert_eq!(app.selected_queue_index(), Some(1));
    }

    #[test]
    fn k_and_up_move_the_selection_up_and_clamp_at_the_top() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("a"), queue("b")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        assert_eq!(app.selected_queue_index(), Some(0));
        app.handle_key(KeyEvent::from(KeyCode::Up));
        assert_eq!(app.selected_queue_index(), Some(0));
    }

    #[test]
    fn reloading_with_fewer_queues_clamps_the_selection() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("a"),
            queue("b"),
            queue("c"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_action(Action::QueuesLoaded(vec![queue("a")]));
        assert_eq!(app.selected_queue_index(), Some(0));
    }

    #[test]
    fn navigation_on_an_empty_table_is_a_noop() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        assert_eq!(app.selected_queue_index(), None);
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        assert_eq!(app.selected_queue_index(), None);
    }
}
