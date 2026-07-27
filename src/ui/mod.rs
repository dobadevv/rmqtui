mod bindings;
mod detail;
mod exchanges;
mod forms;
mod help;
mod messages;
mod queues;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;
use crate::theme;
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

    frame.render_widget(
        Block::default().style(Style::default().fg(theme::TEXT).bg(theme::BASE)),
        frame.area(),
    );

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

fn draw_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let selected = app.view().tab_index().unwrap_or(0);
    let tabs = [
        ("1", "Queues", theme::QUEUES),
        ("2", "Exchanges", theme::EXCHANGES),
        ("3", "Bindings", theme::BINDINGS),
    ];

    let mut spans: Vec<Span> = Vec::new();
    for (index, (number, name, accent)) in tabs.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" │ ", Style::default().fg(theme::DIM)));
        }
        if index == selected {
            spans.push(Span::styled(
                format!(" [{number}] {name} "),
                Style::default()
                    .bg(*accent)
                    .fg(theme::CRUST)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                format!("[{number}]"),
                Style::default().fg(*accent),
            ));
            spans.push(Span::styled(
                format!(" {name}"),
                Style::default().fg(theme::SUBTEXT),
            ));
        }
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER))
        .style(Style::default().bg(theme::BASE));
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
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
    let accent = theme::accent(app.view());
    let line = if app.is_filtering() {
        Line::from(vec![
            Span::styled("/", Style::default().fg(accent)),
            Span::styled(
                app.filter_value().to_string(),
                Style::default().fg(theme::TEXT),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled("filter: ", Style::default().fg(theme::DIM)),
            Span::styled(
                app.filter_value().to_string(),
                Style::default().fg(theme::TEXT),
            ),
            Span::styled("  (/ edit · Esc clear)", Style::default().fg(theme::DIM)),
        ])
    };
    frame.render_widget(
        Paragraph::new(line).style(Style::default().bg(theme::SURFACE0)),
        area,
    );
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let status = Paragraph::new(Line::from(theme::status_spans(app)))
        .style(Style::default().bg(theme::MANTLE));
    frame.render_widget(status, area);
}

#[cfg(test)]
mod tests {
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
        let line: String = crate::theme::status_spans(&app)
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert!(line.contains("Queues"), "got: {line}");
        assert!(line.contains("4.0.5"), "got: {line}");
    }

    #[test]
    fn shows_disconnected_reason() {
        let app = app_with(ConnectionStatus::Disconnected("connection refused".into()));
        let line: String = crate::theme::status_spans(&app)
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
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
    fn browse_view_uses_theme_background_and_text_foreground() {
        let mut app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal =
            ratatui::Terminal::new(backend).expect("test terminal should initialize");

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("queues view should render");

        let empty_body_cell = &terminal.backend().buffer()[(10, 10)];
        assert_eq!(empty_body_cell.bg, crate::theme::BASE);
        assert_eq!(empty_body_cell.fg, crate::theme::TEXT);
    }

    #[test]
    fn queue_form_uses_theme_focus_colors() {
        let mut app = app_with(ConnectionStatus::Connected("4.0.5".into()));
        app.handle_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::Char('n'),
        ));
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal =
            ratatui::Terminal::new(backend).expect("test terminal should initialize");

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("queue form should render");

        let focused_marker = &terminal.backend().buffer()[(1, 1)];
        assert_eq!(focused_marker.symbol(), "▸");
        assert_eq!(focused_marker.fg, crate::theme::QUEUES);
        assert_eq!(focused_marker.bg, crate::theme::SURFACE0);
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
        let quit_key = &terminal.backend().buffer()[(3, 21)];
        assert_eq!(quit_key.symbol(), "q");
        assert_eq!(quit_key.fg, crate::theme::COUNT);
        let quit_description = &terminal.backend().buffer()[(10, 21)];
        assert_eq!(quit_description.fg, crate::theme::SUBTEXT1);
    }
}
