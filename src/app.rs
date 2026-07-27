use std::collections::VecDeque;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::widgets::TableState;
use tokio::sync::{mpsc, watch};

use crate::action::Action;
use crate::input::{Form, Input};
use crate::log;
use crate::rabbit::broker::Broker;
use crate::rabbit::mgmt::MgmtClient;
use crate::rabbit::types::{
    Binding, BindingSpec, Exchange, ExchangeSpec, Message, PublishSpec, Queue, QueueSpec,
};
use crate::views::View;

/// Connection state shown in the status bar. `Connecting` is the startup state
/// before the first `overview` round-trips.
#[derive(Debug, Clone)]
pub enum ConnectionStatus {
    Connecting,
    Connected(String),    // rabbitmq_version
    Disconnected(String), // human-readable reason
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Success,
    Error,
}

/// A snapshot of the row the Detail view is showing. Snapshotting keeps the
/// pane stable across periodic refreshes of the browse tables.
#[derive(Debug, Clone)]
pub enum DetailTarget {
    Queue(Queue),
    Exchange(Exchange),
    Binding(Binding),
}

#[derive(Debug, Clone)]
pub enum PendingAction {
    DeleteQueue(String),
    DeleteExchange(String),
    PurgeQueue(String),
    TailQueue(String),
}

impl PendingAction {
    fn target_name(&self) -> &str {
        match self {
            PendingAction::DeleteQueue(name)
            | PendingAction::DeleteExchange(name)
            | PendingAction::PurgeQueue(name)
            | PendingAction::TailQueue(name) => name,
        }
    }

    fn describe(&self) -> String {
        match self {
            PendingAction::DeleteQueue(name) => format!("Delete queue \"{name}\""),
            PendingAction::DeleteExchange(name) => format!("Delete exchange \"{name}\""),
            PendingAction::PurgeQueue(name) => format!("Purge queue \"{name}\""),
            PendingAction::TailQueue(name) => format!("Tail queue \"{name}\""),
        }
    }
}

pub struct Confirmation {
    action: PendingAction,
    input: Input,
}

impl Confirmation {
    fn new(action: PendingAction) -> Self {
        Self {
            action,
            input: Input::new(),
        }
    }

    pub fn prompt(&self) -> String {
        format!("{}? Type the name to confirm:", self.action.describe())
    }

    pub fn typed(&self) -> &str {
        self.input.value()
    }

    fn is_confirmed(&self) -> bool {
        self.input.value() == self.action.target_name()
    }

    fn handle_key(&mut self, key: KeyEvent) {
        self.input.handle_key(key);
    }
}

/// All UI state, owned on the main task. Background tasks never touch this — they
/// send `Action`s back over `action_tx` (D1: message-passing, no shared state).
pub struct App {
    view: View,
    connection: ConnectionStatus,
    status_message: Option<String>,
    status_kind: Option<StatusKind>,
    should_quit: bool,
    queues: Vec<Queue>,
    queues_table: TableState,
    exchanges: Vec<Exchange>,
    exchanges_table: TableState,
    bindings: Vec<Binding>,
    bindings_table: TableState,
    messages: VecDeque<Message>,
    messages_table: TableState,
    tail_stop: Option<watch::Sender<bool>>,
    tail_queue_name: Option<String>,
    tail_paused: bool,
    filter: Input,
    filtering: bool,
    detail: Option<DetailTarget>,
    detail_scroll: u16,
    form: Option<Form>,
    confirmation: Option<Confirmation>,
    mgmt: MgmtClient,
    broker: Option<Arc<Broker>>,
    action_tx: mpsc::Sender<Action>,
}

impl App {
    pub fn new(mgmt: MgmtClient, action_tx: mpsc::Sender<Action>) -> Self {
        Self {
            view: View::Queues,
            connection: ConnectionStatus::Connecting,
            status_message: None,
            status_kind: None,
            should_quit: false,
            queues: Vec::new(),
            queues_table: TableState::default(),
            exchanges: Vec::new(),
            exchanges_table: TableState::default(),
            bindings: Vec::new(),
            bindings_table: TableState::default(),
            messages: VecDeque::new(),
            messages_table: TableState::default(),
            tail_stop: None,
            tail_queue_name: None,
            tail_paused: false,
            filter: Input::new(),
            filtering: false,
            detail: None,
            detail_scroll: 0,
            form: None,
            confirmation: None,
            mgmt,
            broker: None,
            action_tx,
        }
    }

    pub fn attach_broker(&mut self, broker: Arc<Broker>) {
        self.broker = Some(broker);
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

    pub fn status_kind(&self) -> Option<StatusKind> {
        self.status_kind
    }

    fn set_success_status(&mut self, message: impl Into<String>) {
        self.status_message = Some(message.into());
        self.status_kind = Some(StatusKind::Success);
    }

    fn set_error_status(&mut self, message: impl Into<String>) {
        self.status_message = Some(message.into());
        self.status_kind = Some(StatusKind::Error);
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn queues(&self) -> &[Queue] {
        &self.queues
    }

    pub fn filtered_queues(&self) -> Vec<&Queue> {
        self.queues
            .iter()
            .filter(|queue| self.matches(&queue.name))
            .collect()
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    pub fn messages(&self) -> &VecDeque<Message> {
        &self.messages
    }

    pub fn filtered_exchanges(&self) -> Vec<&Exchange> {
        self.exchanges
            .iter()
            .filter(|exchange| self.matches(&exchange.name))
            .collect()
    }

    pub fn filtered_bindings(&self) -> Vec<&Binding> {
        self.bindings
            .iter()
            .filter(|binding| {
                self.matches(&binding.source)
                    || self.matches(&binding.destination)
                    || self.matches(&binding.routing_key)
            })
            .collect()
    }

    #[cfg_attr(not(test), allow(dead_code))]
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

    pub fn messages_table_state(&self) -> &TableState {
        &self.messages_table
    }

    pub fn messages_table_state_mut(&mut self) -> &mut TableState {
        &mut self.messages_table
    }

    pub fn is_tail_paused(&self) -> bool {
        self.tail_paused
    }

    pub fn tail_queue_name(&self) -> Option<&str> {
        self.tail_queue_name.as_deref()
    }

    pub fn is_filtering(&self) -> bool {
        self.filtering
    }

    pub fn filter_value(&self) -> &str {
        self.filter.value()
    }

    pub fn detail(&self) -> Option<&DetailTarget> {
        self.detail.as_ref()
    }

    pub fn detail_scroll(&self) -> u16 {
        self.detail_scroll
    }

    pub fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    pub fn confirmation(&self) -> Option<&Confirmation> {
        self.confirmation.as_ref()
    }

    // --- synchronous event handlers (never .await) ---

    /// Pure, synchronous key handling. Network work is triggered via `request_*`
    /// spawners, never awaited here (PLAN.md §4.2).
    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.filtering {
            self.handle_filter_key(key);
            return;
        }

        if key.code == KeyCode::Char('?') {
            self.switch_to(View::Help);
            return;
        }

        if self.view == View::Help {
            self.handle_help_key(key);
            return;
        }

        if self.view == View::Detail {
            self.handle_detail_key(key);
            return;
        }

        if matches!(self.view, View::Peek | View::Tail) {
            self.handle_messages_key(key);
            return;
        }

        if matches!(
            self.view,
            View::NewQueue | View::NewExchange | View::NewBinding | View::Publish
        ) {
            self.handle_form_key(key);
            return;
        }

        if self.view == View::Confirm {
            self.handle_confirm_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc => self.handle_escape(),
            KeyCode::Enter => self.open_detail(),
            KeyCode::Char('r') => self.request_refresh(),
            KeyCode::Char('n') => self.open_new_for_current_view(),
            KeyCode::Char('d') => self.confirm_delete_selected(),
            KeyCode::Char('p') => self.confirm_purge_selected(),
            KeyCode::Char('P') => self.open_publish(),
            KeyCode::Char('m') => self.peek_selected_queue(),
            KeyCode::Char('t') => self.confirm_tail_selected(),
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('1') => self.switch_to(View::Queues),
            KeyCode::Char('2') => self.switch_to(View::Exchanges),
            KeyCode::Char('3') => self.switch_to(View::Bindings),
            KeyCode::Tab => self.switch_to(self.view.next()),
            KeyCode::Char('j') | KeyCode::Down => self.select_next(),
            KeyCode::Char('k') | KeyCode::Up => self.select_previous(),
            _ => {}
        }
    }

    fn handle_help_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc => self.switch_to(View::Queues),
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
            Action::MessagesPeeked(messages) => {
                self.messages = messages.into();
                clamp_in(&mut self.messages_table, self.messages.len());
                self.set_success_status(format!("peeked {} messages", self.messages.len()));
                self.view = View::Peek;
            }
            Action::Delivery(message) => {
                self.push_tail_message(message);
                self.view = View::Tail;
            }
            Action::Connected { version } => {
                self.connection = ConnectionStatus::Connected(version);
            }
            Action::Disconnected(reason) => {
                self.connection = ConnectionStatus::Disconnected(reason);
            }
            Action::Success(message) => {
                self.set_success_status(message);
                self.request_refresh();
            }
            Action::Error(message) => {
                self.set_error_status(message);
            }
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

    fn request_declare_queue(&self, spec: QueueSpec) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.declare_queue(&spec).await {
                Ok(()) => Action::Success(format!("created queue \"{}\"", spec.name)),
                Err(error) => {
                    log::line(&format!("declare_queue failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn request_declare_exchange(&self, spec: ExchangeSpec) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.declare_exchange(&spec).await {
                Ok(()) => Action::Success(format!("created exchange \"{}\"", spec.name)),
                Err(error) => {
                    log::line(&format!("declare_exchange failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn request_bind(&self, spec: BindingSpec) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.bind(&spec).await {
                Ok(()) => Action::Success(format!("bound {} → {}", spec.source, spec.destination)),
                Err(error) => {
                    log::line(&format!("bind failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn request_publish(&self, spec: PublishSpec) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let target = if spec.exchange.is_empty() {
                "(default)".to_string()
            } else {
                format!("\"{}\"", spec.exchange)
            };
            let action = match broker.publish(&spec).await {
                Ok(()) => Action::Success(format!(
                    "published to {target} with routing key \"{}\"",
                    spec.routing_key
                )),
                Err(error) => {
                    log::line(&format!("publish failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    pub fn request_peek(&self, queue: String, count: usize) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.peek(&queue, count).await {
                Ok(messages) => Action::MessagesPeeked(messages),
                Err(error) => {
                    log::line(&format!("peek failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    pub fn start_tail(&mut self, queue: String) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };

        if let Some(stop) = self.tail_stop.take() {
            let _ = stop.send(true);
        }
        let (stop_tx, stop_rx) = watch::channel(false);
        self.tail_stop = Some(stop_tx);
        self.tail_queue_name = Some(queue.clone());
        self.tail_paused = false;
        self.clear_messages();
        self.view = View::Tail;
        self.set_success_status(format!("tailing queue \"{queue}\""));

        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            if let Err(error) = broker.consume(&queue, action_tx.clone(), stop_rx).await {
                log::line(&format!("tail failed: {error}"));
                let _ = action_tx.send(Action::Error(error.to_string())).await;
            }
        });
    }

    fn request_delete_queue(&self, name: String) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.delete_queue(&name).await {
                Ok(()) => Action::Success(format!("deleted queue \"{name}\"")),
                Err(error) => {
                    log::line(&format!("delete_queue failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn request_delete_exchange(&self, name: String) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.delete_exchange(&name).await {
                Ok(()) => Action::Success(format!("deleted exchange \"{name}\"")),
                Err(error) => {
                    log::line(&format!("delete_exchange failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn request_purge_queue(&self, name: String) {
        let Some(broker) = self.broker.clone() else {
            let _ = self
                .action_tx
                .try_send(Action::Error("not connected to the AMQP broker".into()));
            return;
        };
        let action_tx = self.action_tx.clone();
        tokio::spawn(async move {
            let action = match broker.purge_queue(&name).await {
                Ok(count) => Action::Success(format!("purged {count} messages from \"{name}\"")),
                Err(error) => {
                    log::line(&format!("purge_queue failed: {error}"));
                    Action::Error(error.to_string())
                }
            };
            let _ = action_tx.send(action).await;
        });
    }

    fn switch_to(&mut self, view: View) {
        self.filter.clear();
        self.filtering = false;
        self.view = view;
        self.clamp_selection(view);
    }

    /// Snapshot the selected browse row into `DetailTarget` and open Detail.
    /// Empty tables or views without a selected row are a no-op.
    fn open_detail(&mut self) {
        let target = match self.view {
            View::Queues => self
                .queues_table
                .selected()
                .and_then(|index| self.filtered_queues().get(index).copied())
                .map(|queue| DetailTarget::Queue(queue.clone())),
            View::Exchanges => self
                .exchanges_table
                .selected()
                .and_then(|index| self.filtered_exchanges().get(index).copied())
                .map(|exchange| DetailTarget::Exchange(exchange.clone())),
            View::Bindings => self
                .bindings_table
                .selected()
                .and_then(|index| self.filtered_bindings().get(index).copied())
                .map(|binding| DetailTarget::Binding(binding.clone())),
            View::Detail
            | View::NewQueue
            | View::NewExchange
            | View::NewBinding
            | View::Confirm
            | View::Publish
            | View::Peek
            | View::Tail
            | View::Help => None,
        };

        if let Some(target) = target {
            self.detail = Some(target);
            self.detail_scroll = 0;
            self.view = View::Detail;
        }
    }

    /// Return to the browse view the snapshot came from, preserving browse state.
    fn close_detail(&mut self) {
        let view = match &self.detail {
            Some(DetailTarget::Queue(_)) => View::Queues,
            Some(DetailTarget::Exchange(_)) => View::Exchanges,
            Some(DetailTarget::Binding(_)) => View::Bindings,
            None => View::Queues,
        };
        self.detail = None;
        self.view = view;
    }

    /// Keys while Detail is open: scroll, return, or quit.
    fn handle_detail_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc => self.close_detail(),
            KeyCode::Char('j') | KeyCode::Down => {
                self.detail_scroll = self.detail_scroll.saturating_add(1);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.detail_scroll = self.detail_scroll.saturating_sub(1);
            }
            _ => {}
        }
    }

    fn handle_messages_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.stop_tail_and_return_to_queues(),
            KeyCode::Char('q') if self.view == View::Tail => self.stop_tail_and_return_to_queues(),
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char(' ') if self.view == View::Tail => self.tail_paused = !self.tail_paused,
            KeyCode::Char('c') => self.clear_messages(),
            KeyCode::Char('j') | KeyCode::Down => {
                select_next_in(&mut self.messages_table, self.messages.len());
            }
            KeyCode::Char('k') | KeyCode::Up => {
                select_previous_in(&mut self.messages_table, self.messages.len());
            }
            _ => {}
        }
    }

    fn open_new_for_current_view(&mut self) {
        match self.view {
            View::Queues => {
                self.form = Some(Form::new(&[("name", ""), ("durable (true/false)", "true")]));
                self.view = View::NewQueue;
            }
            View::Exchanges => {
                self.form = Some(Form::new(&[
                    ("name", ""),
                    ("type (direct/fanout/topic/headers)", "topic"),
                    ("durable (true/false)", "true"),
                ]));
                self.view = View::NewExchange;
            }
            View::Bindings => self.open_new_binding(),
            _ => {}
        }
    }

    fn open_new_binding(&mut self) {
        self.form = Some(Form::new(&[
            ("source exchange", ""),
            ("destination queue", ""),
            ("routing key", ""),
        ]));
        self.view = View::NewBinding;
    }

    /// Open an empty publish form. An empty exchange targets the default
    /// exchange, so no field is seeded.
    fn open_publish(&mut self) {
        self.form = Some(Form::new(&[
            ("exchange", ""),
            ("routing key", ""),
            ("body", ""),
            ("content type", ""),
        ]));
        self.view = View::Publish;
    }

    fn handle_form_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.close_form(),
            KeyCode::Enter => self.submit_current_form(),
            KeyCode::Tab => {
                if let Some(form) = self.form.as_mut() {
                    form.focus_next();
                }
            }
            KeyCode::BackTab => {
                if let Some(form) = self.form.as_mut() {
                    form.focus_previous();
                }
            }
            _ => {
                if let Some(form) = self.form.as_mut() {
                    form.handle_key(key);
                }
            }
        }
    }

    fn submit_current_form(&mut self) {
        match self.view {
            View::NewQueue => {
                let Some(spec) = self.build_queue_spec() else {
                    return;
                };
                self.request_declare_queue(spec);
            }
            View::NewExchange => {
                let Some(spec) = self.build_exchange_spec() else {
                    return;
                };
                self.request_declare_exchange(spec);
            }
            View::NewBinding => {
                let Some(spec) = self.build_binding_spec() else {
                    return;
                };
                self.request_bind(spec);
            }
            View::Publish => {
                let spec = self.build_publish_spec();
                self.request_publish(spec);
            }
            _ => return,
        }
        self.close_form();
    }

    fn close_form(&mut self) {
        let view = match self.view {
            View::NewExchange => View::Exchanges,
            View::NewBinding => View::Bindings,
            _ => View::Queues,
        };
        self.form = None;
        self.view = view;
    }

    fn build_queue_spec(&mut self) -> Option<QueueSpec> {
        let (name, durable) = {
            let form = self.form.as_ref()?;
            (form.value(0).trim().to_string(), parse_bool(form.value(1)))
        };
        if name.is_empty() {
            self.set_error_status("queue name is required");
            return None;
        }
        Some(QueueSpec { name, durable })
    }

    fn build_exchange_spec(&mut self) -> Option<ExchangeSpec> {
        let (name, kind, durable) = {
            let form = self.form.as_ref()?;
            (
                form.value(0).trim().to_string(),
                form.value(1).trim().to_string(),
                parse_bool(form.value(2)),
            )
        };
        if name.is_empty() {
            self.set_error_status("exchange name is required");
            return None;
        }
        if kind.is_empty() {
            self.set_error_status("exchange type is required");
            return None;
        }
        Some(ExchangeSpec {
            name,
            kind,
            durable,
        })
    }

    fn build_binding_spec(&mut self) -> Option<BindingSpec> {
        let (source, destination, routing_key) = {
            let form = self.form.as_ref()?;
            (
                form.value(0).trim().to_string(),
                form.value(1).trim().to_string(),
                form.value(2).trim().to_string(),
            )
        };
        if source.is_empty() || destination.is_empty() {
            self.set_error_status("source and destination are required");
            return None;
        }
        Some(BindingSpec {
            source,
            destination,
            routing_key,
        })
    }

    /// Read the publish form into a `PublishSpec`. The body is not trimmed
    /// because payload whitespace is meaningful.
    fn build_publish_spec(&self) -> PublishSpec {
        let form = self.form.as_ref();
        let exchange = form.map_or(String::new(), |form| form.value(0).trim().to_string());
        let routing_key = form.map_or(String::new(), |form| form.value(1).trim().to_string());
        let body = form.map_or(String::new(), |form| form.value(2).to_string());
        let content_type = form
            .map(|form| form.value(3).trim().to_string())
            .filter(|value| !value.is_empty());
        PublishSpec {
            exchange,
            routing_key,
            body: body.into_bytes(),
            content_type,
        }
    }

    fn confirm_delete_selected(&mut self) {
        let action = match self.view {
            View::Queues => self.selected_queue_name().map(PendingAction::DeleteQueue),
            View::Exchanges => {
                let Some(name) = self.selected_exchange_name() else {
                    return;
                };
                if name.is_empty() {
                    self.set_error_status("the default exchange cannot be deleted");
                    return;
                }
                Some(PendingAction::DeleteExchange(name))
            }
            _ => None,
        };
        if let Some(action) = action {
            self.confirmation = Some(Confirmation::new(action));
            self.view = View::Confirm;
        }
    }

    fn confirm_purge_selected(&mut self) {
        if self.view != View::Queues {
            return;
        }
        if let Some(name) = self.selected_queue_name() {
            self.confirmation = Some(Confirmation::new(PendingAction::PurgeQueue(name)));
            self.view = View::Confirm;
        }
    }

    fn peek_selected_queue(&mut self) {
        let Some(queue) = self.selected_queue_name() else {
            self.set_error_status("select a queue to peek messages");
            return;
        };
        self.request_peek(queue, 10);
    }

    fn confirm_tail_selected(&mut self) {
        let Some(queue) = self.selected_queue_name() else {
            self.set_error_status("select a queue to tail messages");
            return;
        };
        self.confirmation = Some(Confirmation::new(PendingAction::TailQueue(queue)));
        self.view = View::Confirm;
    }

    fn selected_queue_name(&self) -> Option<String> {
        self.queues_table
            .selected()
            .and_then(|index| self.filtered_queues().get(index).copied())
            .map(|queue| queue.name.clone())
    }

    fn selected_exchange_name(&self) -> Option<String> {
        self.exchanges_table
            .selected()
            .and_then(|index| self.filtered_exchanges().get(index).copied())
            .map(|exchange| exchange.name.clone())
    }

    fn handle_confirm_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.close_confirm(),
            KeyCode::Enter => self.submit_confirmation(),
            _ => {
                if let Some(confirmation) = self.confirmation.as_mut() {
                    confirmation.handle_key(key);
                }
            }
        }
    }

    fn submit_confirmation(&mut self) {
        let action = match self.confirmation.as_ref() {
            Some(confirmation) if confirmation.is_confirmed() => confirmation.action.clone(),
            Some(_) => {
                self.set_error_status("typed name does not match");
                return;
            }
            None => return,
        };
        match action {
            PendingAction::DeleteQueue(name) => self.request_delete_queue(name),
            PendingAction::DeleteExchange(name) => self.request_delete_exchange(name),
            PendingAction::PurgeQueue(name) => self.request_purge_queue(name),
            PendingAction::TailQueue(name) => {
                self.close_confirm();
                self.start_tail(name);
                return;
            }
        }
        self.close_confirm();
    }

    fn close_confirm(&mut self) {
        let view = match self
            .confirmation
            .as_ref()
            .map(|confirmation| &confirmation.action)
        {
            Some(PendingAction::DeleteExchange(_)) => View::Exchanges,
            _ => View::Queues,
        };
        self.confirmation = None;
        self.view = view;
    }

    /// Esc outside filter mode clears an applied filter before quitting.
    fn handle_escape(&mut self) {
        if self.filter.is_empty() {
            self.should_quit = true;
        } else {
            self.filter.clear();
            self.clamp_selection(self.view);
        }
    }

    /// While filtering, text edits the query; Enter applies it and Esc clears it.
    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filtering = false;
                self.filter.clear();
                self.clamp_selection(self.view);
            }
            KeyCode::Enter => self.filtering = false,
            _ => {
                self.filter.handle_key(key);
                self.clamp_selection(self.view);
            }
        }
    }

    fn current_len(&self) -> usize {
        self.row_count(self.view)
    }

    fn current_table_mut(&mut self) -> Option<&mut TableState> {
        match self.view {
            View::Queues => Some(&mut self.queues_table),
            View::Exchanges => Some(&mut self.exchanges_table),
            View::Bindings => Some(&mut self.bindings_table),
            View::Peek | View::Tail => Some(&mut self.messages_table),
            View::Detail
            | View::NewQueue
            | View::NewExchange
            | View::NewBinding
            | View::Confirm
            | View::Publish
            | View::Help => None,
        }
    }

    fn select_next(&mut self) {
        let len = self.current_len();
        if let Some(state) = self.current_table_mut() {
            select_next_in(state, len);
        }
    }

    fn select_previous(&mut self) {
        let len = self.current_len();
        if let Some(state) = self.current_table_mut() {
            select_previous_in(state, len);
        }
    }

    /// Keep `view`'s selection in range after a reload or filter change.
    fn clamp_selection(&mut self, view: View) {
        let len = self.row_count(view);
        let state = match view {
            View::Queues => &mut self.queues_table,
            View::Exchanges => &mut self.exchanges_table,
            View::Bindings => &mut self.bindings_table,
            View::Peek | View::Tail => &mut self.messages_table,
            View::Detail
            | View::NewQueue
            | View::NewExchange
            | View::NewBinding
            | View::Confirm
            | View::Publish
            | View::Help => return,
        };
        clamp_in(state, len);
    }

    /// Rows currently loaded for `view` (Task 6 makes this filter-aware).
    fn row_count(&self, view: View) -> usize {
        if view == self.view {
            match view {
                View::Queues => self.filtered_queues().len(),
                View::Exchanges => self.filtered_exchanges().len(),
                View::Bindings => self.filtered_bindings().len(),
                View::Peek | View::Tail => self.messages.len(),
                View::Detail
                | View::NewQueue
                | View::NewExchange
                | View::NewBinding
                | View::Confirm
                | View::Publish
                | View::Help => 0,
            }
        } else {
            match view {
                View::Queues => self.queues.len(),
                View::Exchanges => self.exchanges.len(),
                View::Bindings => self.bindings.len(),
                View::Peek | View::Tail => self.messages.len(),
                View::Detail
                | View::NewQueue
                | View::NewExchange
                | View::NewBinding
                | View::Confirm
                | View::Publish
                | View::Help => 0,
            }
        }
    }

    fn push_tail_message(&mut self, message: Message) {
        if self.messages.len() == 500 {
            self.messages.pop_front();
        }
        self.messages.push_back(message);
        if !self.tail_paused {
            let last = self.messages.len().saturating_sub(1);
            self.messages_table.select(Some(last));
        }
    }

    fn clear_messages(&mut self) {
        self.messages.clear();
        self.messages_table.select(None);
    }

    fn stop_tail_and_return_to_queues(&mut self) {
        if let Some(stop) = self.tail_stop.take() {
            let _ = stop.send(true);
        }
        self.tail_queue_name = None;
        self.tail_paused = false;
        self.view = View::Queues;
    }

    /// Case-insensitive substring match; an empty query matches every row.
    fn matches(&self, text: &str) -> bool {
        let query = self.filter.value().to_lowercase();
        query.is_empty() || text.to_lowercase().contains(&query)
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

fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "true" | "yes" | "y" | "1"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::types::{Binding, Exchange, Message, Queue};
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
            durable: true,
            messages_ready: 0,
            messages_unacknowledged: 0,
            consumers: 0,
            state: "running".into(),
            arguments: serde_json::Value::Null,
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

    fn message(body: &str) -> Message {
        Message {
            routing_key: "orders.created".into(),
            exchange: "events".into(),
            redelivered: false,
            content_type: Some("text/plain".into()),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            received_at: std::time::Instant::now(),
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
    fn question_mark_opens_help_from_queues() {
        let mut app = test_app();

        app.handle_key(KeyEvent::from(KeyCode::Char('?')));

        assert_eq!(app.view(), View::Help);
    }

    #[test]
    fn question_mark_opens_help_from_tail_without_clearing_messages() {
        let mut app = test_app();
        app.handle_action(Action::Delivery(message("one")));

        app.handle_key(KeyEvent::from(KeyCode::Char('?')));

        assert_eq!(app.view(), View::Help);
        assert_eq!(app.messages().len(), 1);
    }

    #[test]
    fn esc_leaves_help_for_queues() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('?')));

        app.handle_key(KeyEvent::from(KeyCode::Esc));

        assert_eq!(app.view(), View::Queues);
    }

    #[test]
    fn q_quits_from_help() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('?')));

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
    fn error_action_marks_status_kind_error() {
        let mut app = test_app();
        app.handle_action(Action::Error("boom".into()));
        assert_eq!(app.status_kind(), Some(StatusKind::Error));
        assert_eq!(app.status_message(), Some("boom"));
    }

    #[test]
    fn success_status_replaces_previous_error_kind() {
        let mut app = test_app();
        app.set_error_status("boom");

        app.set_success_status("tailing queue \"orders\"");

        assert_eq!(app.status_kind(), Some(StatusKind::Success));
        assert_eq!(app.status_message(), Some("tailing queue \"orders\""));
    }

    #[tokio::test]
    async fn success_action_marks_status_kind_success() {
        let mut app = test_app();
        app.handle_action(Action::Success("done".into()));
        assert_eq!(app.status_kind(), Some(StatusKind::Success));
    }

    #[tokio::test]
    async fn success_action_sets_the_status_and_refreshes() {
        let mut app = test_app();
        app.handle_action(Action::Success("created queue \"orders\"".into()));
        assert_eq!(app.status_message(), Some("created queue \"orders\""));
    }

    #[test]
    fn queues_loaded_stores_rows_and_selects_the_first() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("a"), queue("b")]));
        assert_eq!(app.queues().len(), 2);
        assert_eq!(app.selected_queue_index(), Some(0));
    }

    #[test]
    fn messages_peeked_opens_peek_view_and_selects_first_message() {
        let mut app = test_app();

        app.handle_action(Action::MessagesPeeked(vec![message("one"), message("two")]));

        assert_eq!(app.view(), View::Peek);
        assert_eq!(app.messages().len(), 2);
        assert_eq!(app.messages_table_state().selected(), Some(0));
        assert_eq!(app.status_message(), Some("peeked 2 messages"));
    }

    #[test]
    fn delivery_appends_to_tail_buffer_and_caps_at_500() {
        let mut app = test_app();

        for index in 0..501 {
            app.handle_action(Action::Delivery(message(&format!("message {index}"))));
        }

        assert_eq!(app.view(), View::Tail);
        assert_eq!(app.messages().len(), 500);
        assert_eq!(
            app.messages().front().unwrap().body_utf8_lossy(),
            "message 1"
        );
        assert_eq!(
            app.messages().back().unwrap().body_utf8_lossy(),
            "message 500"
        );
    }

    #[test]
    fn space_toggles_tail_pause() {
        let mut app = test_app();
        app.handle_action(Action::Delivery(message("one")));

        app.handle_key(KeyEvent::from(KeyCode::Char(' ')));
        assert!(app.is_tail_paused());

        app.handle_key(KeyEvent::from(KeyCode::Char(' ')));
        assert!(!app.is_tail_paused());
    }

    #[test]
    fn c_clears_messages_without_leaving_tail_view() {
        let mut app = test_app();
        app.handle_action(Action::Delivery(message("one")));

        app.handle_key(KeyEvent::from(KeyCode::Char('c')));

        assert_eq!(app.view(), View::Tail);
        assert!(app.messages().is_empty());
        assert_eq!(app.messages_table_state().selected(), None);
    }

    #[test]
    fn m_without_a_selected_queue_shows_status_message() {
        let mut app = test_app();

        app.handle_key(KeyEvent::from(KeyCode::Char('m')));

        assert_eq!(
            app.status_message(),
            Some("select a queue to peek messages")
        );
        assert_eq!(app.view(), View::Queues);
    }

    #[test]
    fn t_on_selected_queue_requires_typed_confirmation() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));

        app.handle_key(KeyEvent::from(KeyCode::Char('t')));

        assert_eq!(app.view(), View::Confirm);
        assert!(
            app.confirmation()
                .unwrap()
                .prompt()
                .contains("Tail queue \"orders\"")
        );
    }

    #[test]
    fn esc_from_tail_stops_tail_and_returns_to_queues() {
        let mut app = test_app();
        app.handle_action(Action::Delivery(message("one")));

        app.handle_key(KeyEvent::from(KeyCode::Esc));

        assert_eq!(app.view(), View::Queues);
        assert_eq!(app.tail_queue_name(), None);
        assert!(!app.is_tail_paused());
    }

    #[test]
    fn n_on_queues_opens_the_new_queue_form() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        assert_eq!(app.view(), View::NewQueue);
        assert_eq!(app.form().map(|f| f.fields().len()), Some(2));
    }

    #[test]
    fn d_on_a_selected_queue_opens_the_confirm_view() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        assert_eq!(app.view(), View::Confirm);
        assert!(app.confirmation().unwrap().prompt().contains("orders"));
    }

    #[test]
    fn confirm_requires_the_exact_typed_name() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        for c in "wrong".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Confirm, "must not act on a mismatch");
        assert_eq!(app.status_message(), Some("typed name does not match"));
    }

    #[test]
    fn confirm_with_the_matching_name_closes_the_view() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        for c in "orders".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Queues);
        assert!(app.confirmation().is_none());
    }

    #[test]
    fn esc_cancels_the_confirmation() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Queues);
        assert!(app.confirmation().is_none());
    }

    #[test]
    fn p_on_a_selected_queue_opens_a_purge_confirmation() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('p')));
        assert_eq!(app.view(), View::Confirm);
        assert!(
            app.confirmation()
                .unwrap()
                .prompt()
                .to_lowercase()
                .contains("purge")
        );
    }

    #[test]
    fn d_on_a_selected_exchange_confirms_and_returns_to_exchanges() {
        let mut app = test_app();
        app.handle_action(Action::ExchangesLoaded(vec![exchange("events")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        assert_eq!(app.view(), View::Confirm);
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Exchanges);
    }

    #[test]
    fn d_on_the_default_exchange_does_not_open_confirmation() {
        let mut app = test_app();
        app.handle_action(Action::ExchangesLoaded(vec![exchange("")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('d')));
        assert_eq!(app.view(), View::Exchanges);
        assert!(app.confirmation().is_none());
        assert_eq!(
            app.status_message(),
            Some("the default exchange cannot be deleted")
        );
    }

    #[test]
    fn typing_in_the_form_edits_the_focused_field() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        for c in "orders".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        assert_eq!(app.form().map(|f| f.value(0)), Some("orders"));
    }

    #[test]
    fn capital_p_opens_the_publish_form() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        assert_eq!(app.view(), View::Publish);
        assert_eq!(app.form().map(|f| f.fields().len()), Some(4));
    }

    #[test]
    fn typing_edits_the_focused_publish_field() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        for c in "events".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        assert_eq!(app.form().map(|f| f.value(0)), Some("events"));
    }

    #[test]
    fn esc_cancels_the_publish_form_and_returns_to_queues() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Queues);
        assert!(app.form().is_none());
    }

    #[test]
    fn build_publish_spec_reads_all_four_fields() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        for c in "events".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        for c in "order.new".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        for c in "hello".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        for c in "text/plain".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }

        let spec = app.build_publish_spec();
        assert_eq!(spec.exchange, "events");
        assert_eq!(spec.routing_key, "order.new");
        assert_eq!(spec.body, b"hello".to_vec());
        assert_eq!(spec.content_type.as_deref(), Some("text/plain"));
    }

    #[test]
    fn build_publish_spec_treats_an_empty_content_type_as_none() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        let spec = app.build_publish_spec();
        assert_eq!(
            spec.exchange, "",
            "empty exchange targets the default exchange"
        );
        assert!(spec.body.is_empty());
        assert!(spec.content_type.is_none());
    }

    #[test]
    fn submitting_a_publish_without_a_broker_closes_the_form() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('P')));
        for c in "events".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Queues);
        assert!(app.form().is_none());
    }

    #[test]
    fn tab_moves_form_focus() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(app.form().map(|f| f.focused()), Some(1));
    }

    #[test]
    fn esc_cancels_the_form_and_returns_to_queues() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Queues);
        assert!(app.form().is_none());
    }

    #[test]
    fn submitting_an_empty_queue_name_keeps_the_form_open_with_an_error() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::NewQueue);
        assert_eq!(app.status_message(), Some("queue name is required"));
        assert_eq!(app.status_kind(), Some(StatusKind::Error));
    }

    #[test]
    fn submitting_a_queue_without_a_broker_closes_the_form() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        for c in "orders".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Queues);
        assert!(app.form().is_none());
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
    fn n_on_exchanges_opens_the_new_exchange_form() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        assert_eq!(app.view(), View::NewExchange);
        assert_eq!(app.form().map(|f| f.fields().len()), Some(3));
        assert_eq!(app.form().map(|f| f.value(1)), Some("topic"));
    }

    #[test]
    fn cancelling_the_exchange_form_returns_to_exchanges() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Exchanges);
    }

    #[test]
    fn submitting_an_empty_exchange_name_keeps_the_form_open() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::NewExchange);
        assert_eq!(app.status_message(), Some("exchange name is required"));
    }

    #[test]
    fn bindings_loaded_stores_rows_and_selects_the_first() {
        let mut app = test_app();
        app.handle_action(Action::BindingsLoaded(vec![binding(
            "events", "orders", "o.*",
        )]));
        assert_eq!(app.filtered_bindings().len(), 1);
        assert_eq!(app.bindings_table_state().selected(), Some(0));
    }

    #[test]
    fn n_opens_the_new_binding_form_from_the_bindings_view() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        assert_eq!(app.view(), View::NewBinding);
        assert_eq!(app.form().map(|f| f.fields().len()), Some(3));
    }

    #[test]
    fn cancelling_the_binding_form_returns_to_bindings() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Bindings);
    }

    #[test]
    fn submitting_a_binding_without_a_source_keeps_the_form_open() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('3')));
        app.handle_key(KeyEvent::from(KeyCode::Char('n')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::NewBinding);
        assert_eq!(
            app.status_message(),
            Some("source and destination are required")
        );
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
    fn slash_enters_filtering_mode() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        assert!(app.is_filtering());
    }

    #[test]
    fn typing_while_filtering_narrows_the_current_table() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("orders"),
            queue("payments"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        for c in "ord".chars() {
            app.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        let names: Vec<&str> = app
            .filtered_queues()
            .iter()
            .map(|queue| queue.name.as_str())
            .collect();
        assert_eq!(names, vec!["orders"]);
    }

    #[test]
    fn filtering_is_case_insensitive() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("Orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('o')));
        assert_eq!(app.filtered_queues().len(), 1);
    }

    #[test]
    fn enter_keeps_the_filter_and_exits_filtering_mode() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("orders"),
            queue("payments"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('o')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(!app.is_filtering());
        assert_eq!(app.filter_value(), "o");
        assert_eq!(app.filtered_queues().len(), 1);
    }

    #[test]
    fn esc_while_filtering_clears_the_query() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("orders"),
            queue("payments"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('o')));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(!app.is_filtering());
        assert!(app.filter_value().is_empty());
        assert_eq!(app.filtered_queues().len(), 2);
        assert!(!app.should_quit(), "Esc should clear the filter, not quit");
    }

    #[test]
    fn esc_clears_an_applied_filter_before_quitting() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('x')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(app.filter_value().is_empty());
        assert!(!app.should_quit());
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(app.should_quit());
    }

    #[test]
    fn command_keys_are_typed_into_the_filter_while_filtering() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        assert!(!app.should_quit());
        assert_eq!(app.filter_value(), "q");
    }

    #[test]
    fn switching_views_clears_the_filter() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('o')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        assert!(app.filter_value().is_empty());
        assert_eq!(app.view(), View::Exchanges);
    }

    #[test]
    fn narrowing_the_filter_clamps_the_selection() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("a1"),
            queue("a2"),
            queue("b1"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('a')));
        assert_eq!(app.queues_table_state().selected(), Some(1));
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

    #[test]
    fn enter_opens_the_detail_view_for_the_selected_queue() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("orders"),
            queue("payments"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Detail);
        match app.detail() {
            Some(DetailTarget::Queue(queue)) => assert_eq!(queue.name, "payments"),
            other => panic!("expected a queue detail, got {other:?}"),
        }
    }

    #[test]
    fn esc_returns_from_detail_to_the_source_browse_view() {
        let mut app = test_app();
        app.handle_action(Action::ExchangesLoaded(vec![exchange("events")]));
        app.handle_key(KeyEvent::from(KeyCode::Char('2')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Detail);
        assert!(matches!(app.detail(), Some(DetailTarget::Exchange(_))));
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Exchanges);
        assert!(app.detail().is_none());
    }

    #[test]
    fn enter_with_no_selection_does_not_open_detail() {
        let mut app = test_app();
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Queues);
        assert!(app.detail().is_none());
    }

    #[test]
    fn j_and_k_scroll_the_detail_pane_and_clamp_at_the_top() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![queue("orders")]));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        app.handle_key(KeyEvent::from(KeyCode::Char('j')));
        assert_eq!(app.detail_scroll(), 2);
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        assert_eq!(app.detail_scroll(), 1);
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        app.handle_key(KeyEvent::from(KeyCode::Char('k')));
        assert_eq!(app.detail_scroll(), 0);
    }

    #[test]
    fn returning_from_detail_keeps_the_applied_filter() {
        let mut app = test_app();
        app.handle_action(Action::QueuesLoaded(vec![
            queue("orders"),
            queue("payments"),
        ]));
        app.handle_key(KeyEvent::from(KeyCode::Char('/')));
        app.handle_key(KeyEvent::from(KeyCode::Char('o')));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.view(), View::Detail);
        app.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.view(), View::Queues);
        assert_eq!(app.filter_value(), "o");
        assert_eq!(app.filtered_queues().len(), 1);
    }
}
