mod bindings;
mod detail;
mod exchanges;
mod forms;
mod help;
mod messages;
mod queues;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph, Tabs};

use crate::app::{App, ConnectionStatus};
use crate::views::View;

/// Draw the whole screen: the current body view, filter line, and status bar.
/// Called every frame from the loop; must never `.await` or block (PLAN.md §4.2).
pub fn draw(frame: &mut Frame, app: &mut App) {
    let show_tabs = app.view().tab_index().is_some();
    let show_filter = app.is_filtering() || !app.filter_value().is_empty();

    let mut constraints: Vec<Constraint> = Vec::new();
    if show_tabs {
        constraints.push(Constraint::Length(3));
    }
    constraints.push(Constraint::Min(1));
    if show_filter {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Length(1));

    let areas = Layout::vertical(constraints).split(frame.area());

    let mut next = 0;
    if show_tabs {
        draw_tabs(frame, app, areas[next]);
        next += 1;
    }
    draw_body(frame, app, areas[next]);
    next += 1;
    if show_filter {
        draw_filter(frame, app, areas[next]);
        next += 1;
    }
    draw_status(frame, app, areas[next]);
}

/// Render the top tab strip for the browse views. Only called when the current
/// view has a `tab_index`; the selected tab is highlighted bold + reversed.
fn draw_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let selected = app.view().tab_index().unwrap_or(0);
    let tabs = Tabs::new(vec!["[1] Queues", "[2] Exchanges", "[3] Bindings"])
        .select(selected)
        .divider("│")
        .block(Block::default().borders(Borders::ALL))
        .highlight_style(
            Style::default()
                .add_modifier(Modifier::BOLD)
                .add_modifier(Modifier::REVERSED),
        );
    frame.render_widget(tabs, area);
}

fn draw_body(frame: &mut Frame, app: &mut App, area: Rect) {
    match app.view() {
        View::Queues => queues::draw(frame, app, area),
        View::Exchanges => exchanges::draw(frame, app, area),
        View::Bindings => bindings::draw(frame, app, area),
        View::Detail => detail::draw(frame, app, area),
        View::NewQueue | View::NewExchange | View::NewBinding | View::Publish => {
            forms::draw_form(frame, app, area)
        }
        View::Confirm => forms::draw_confirm(frame, app, area),
        View::Peek | View::Tail => messages::draw(frame, app, area),
        View::Help => help::draw(frame, app, area),
    }
}

fn draw_filter(frame: &mut Frame, app: &App, area: Rect) {
    let text = if app.is_filtering() {
        format!("/{}", app.filter_value())
    } else {
        format!("filter: {}  (/ edit · Esc clear)", app.filter_value())
    };
    let filter =
        Paragraph::new(Line::from(text)).style(Style::default().bg(Color::Blue).fg(Color::White));
    frame.render_widget(filter, area);
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let status = Paragraph::new(Line::from(status_line(app)))
        .style(Style::default().bg(Color::DarkGray).fg(Color::White));
    frame.render_widget(status, area);
}

/// Build the status-bar text: current view, connection state, and any last
/// success/error message. Pure so it can be unit-tested without a terminal.
fn status_line(app: &App) -> String {
    let connection = match app.connection() {
        ConnectionStatus::Connecting => "connecting…".to_string(),
        ConnectionStatus::Connected(version) => format!("connected · RabbitMQ {version}"),
        ConnectionStatus::Disconnected(reason) => format!("disconnected · {reason}"),
    };
    let mut line = format!(" {} │ {} ", app.view().title(), connection);
    if let Some(message) = app.status_message()
        && !message.is_empty()
    {
        line.push_str(&format!("│ {message} "));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, ConnectionStatus};
    use crate::rabbit::mgmt::MgmtClient;
    use tokio::sync::mpsc;

    fn app_with(connection: ConnectionStatus) -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(match connection {
            ConnectionStatus::Connected(version) => crate::action::Action::Connected { version },
            ConnectionStatus::Disconnected(reason) => crate::action::Action::Disconnected(reason),
            ConnectionStatus::Connecting => crate::action::Action::Error(String::new()),
        });
        app
    }

    #[test]
    fn shows_view_and_connected_version() {
        let app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        let line = status_line(&app);
        assert!(line.contains("Queues"), "got: {line}");
        assert!(line.contains("4.0.5"), "got: {line}");
    }

    #[test]
    fn shows_disconnected_reason() {
        let app = app_with(ConnectionStatus::Disconnected("connection refused".into()));
        let line = status_line(&app);
        assert!(line.contains("connection refused"), "got: {line}");
    }

    #[test]
    fn browse_view_renders_the_tab_strip() {
        let mut app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal =
            ratatui::Terminal::new(backend).expect("test terminal should initialize");

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("queues view should render");

        let rendered = format!("{:?}", terminal.backend().buffer());
        assert!(rendered.contains("[1] Queues"), "got: {rendered}");
        assert!(rendered.contains("[2] Exchanges"), "got: {rendered}");
        assert!(rendered.contains("[3] Bindings"), "got: {rendered}");
    }

    #[test]
    fn help_view_has_no_tab_strip() {
        let mut app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        app.handle_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::Char('?'),
        ));
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal =
            ratatui::Terminal::new(backend).expect("test terminal should initialize");

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("help view should render");

        let rendered = format!("{:?}", terminal.backend().buffer());
        assert!(!rendered.contains("[1] Queues"), "got: {rendered}");
    }

    #[test]
    fn help_screen_renders_keymap() {
        let mut app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        app.handle_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::Char('?'),
        ));
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal =
            ratatui::Terminal::new(backend).expect("test terminal should initialize");

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("help view should render");

        let rendered = format!("{:?}", terminal.backend().buffer());
        assert!(rendered.contains("Help"), "got: {rendered}");
        assert!(rendered.contains("1/2/3"), "got: {rendered}");
        assert!(rendered.contains("n"), "got: {rendered}");
        assert!(rendered.contains("P"), "got: {rendered}");
        assert!(rendered.contains("m"), "got: {rendered}");
        assert!(rendered.contains("t"), "got: {rendered}");
        assert!(rendered.contains("Esc"), "got: {rendered}");
    }
}
