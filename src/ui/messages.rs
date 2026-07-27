use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};

use crate::app::App;
use crate::rabbit::types::Message;
use crate::theme;
use crate::views::View;

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let panes =
        Layout::horizontal([Constraint::Percentage(42), Constraint::Percentage(58)]).split(area);
    draw_list(frame, app, panes[0]);
    draw_body(frame, app, panes[1]);
}

fn draw_list(frame: &mut Frame, app: &mut App, area: Rect) {
    let title = match app.view() {
        View::Tail => tail_title(app),
        _ => "Peeked Messages".to_string(),
    };
    let rows: Vec<Row<'static>> = app
        .messages()
        .iter()
        .enumerate()
        .map(|(index, message)| {
            let state_style = if message.redelivered {
                Style::default().fg(theme::COUNT)
            } else {
                Style::default().fg(theme::DIM)
            };
            Row::new([
                Cell::from((index + 1).to_string()),
                Cell::from(message.routing_key.clone()),
                Cell::from(redelivered_label(message)).style(state_style),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(4),
            Constraint::Percentage(70),
            Constraint::Length(11),
        ],
    )
    .header(
        Row::new(["#", "Routing key", "State"]).style(
            Style::default()
                .fg(theme::INFO)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER))
            .title(Span::styled(title, Style::default().fg(theme::INFO)))
            .style(Style::default().fg(theme::TEXT).bg(theme::BASE)),
    )
    .row_highlight_style(Style::default().bg(theme::SELECTION))
    .highlight_symbol(Span::styled("▸ ", Style::default().fg(theme::INFO)));
    frame.render_stateful_widget(table, area, app.messages_table_state_mut());
}

fn draw_body(frame: &mut Frame, app: &App, area: Rect) {
    let selected = app
        .messages_table_state()
        .selected()
        .and_then(|index| app.messages().get(index));
    let lines = match selected {
        Some(message) => message_lines(message),
        None => vec![Line::from("no message selected")],
    };
    let paragraph = Paragraph::new(lines)
        .style(Style::default().fg(theme::TEXT).bg(theme::BASE))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled("Body", Style::default().fg(theme::INFO)))
                .style(Style::default().fg(theme::TEXT).bg(theme::BASE)),
        );
    frame.render_widget(paragraph, area);
}

fn message_lines(message: &Message) -> Vec<Line<'static>> {
    let mut lines = vec![
        field("Exchange", message.exchange_label().to_string()),
        field("Routing key", message.routing_key.clone()),
        field("Content type", message.content_type_label().to_string()),
        field("Redelivered", redelivered_label(message)),
        Line::from(""),
        section("Headers"),
    ];
    if message.headers.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (none)",
            Style::default().fg(theme::DIM),
        )));
    } else {
        lines.extend(message.headers.iter().map(|(key, value)| {
            Line::from(vec![
                Span::styled(format!("  {key}: "), Style::default().fg(theme::INFO)),
                Span::styled(value.clone(), Style::default().fg(theme::TEXT)),
            ])
        }));
    }
    lines.push(Line::from(""));
    lines.push(section("Body"));
    lines.extend(
        message
            .body_utf8_lossy()
            .lines()
            .map(|line| Line::from(format!("  {line}"))),
    );
    lines
}

fn tail_title(app: &App) -> String {
    let queue = app.tail_queue_name().unwrap_or("(unknown)");
    let state = if app.is_tail_paused() {
        "paused"
    } else {
        "live"
    };
    format!("Tail - {queue} - {state}")
}

fn field(label: &str, value: String) -> Line<'static> {
    theme::field_line(label, Span::styled(value, Style::default().fg(theme::TEXT)))
}

fn section(title: &str) -> Line<'static> {
    theme::section_line(title)
}

fn redelivered_label(message: &Message) -> String {
    if message.redelivered {
        "redelivered".to_string()
    } else {
        "new".to_string()
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::rabbit::types::Message;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tokio::sync::mpsc;

    fn message(body: &str) -> Message {
        Message {
            routing_key: "orders.created".into(),
            exchange: "events".into(),
            redelivered: true,
            content_type: Some("text/plain".into()),
            headers: vec![("x-request-id".into(), "req-1".into())],
            body: body.as_bytes().to_vec(),
            received_at: std::time::Instant::now(),
        }
    }

    fn app_with_message() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(Action::MessagesPeeked(vec![message("hello from queue")]));
        app
    }

    #[test]
    fn peek_view_renders_list_and_body() {
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        let mut app = app_with_message();

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("ui test draw should succeed");

        let buffer = terminal.backend().buffer();
        let rendered = format!("{buffer:?}");
        assert!(rendered.contains("Peeked Messages"), "got: {rendered}");
        assert!(rendered.contains("orders.created"), "got: {rendered}");
        assert!(rendered.contains("hello from queue"), "got: {rendered}");
    }

    #[test]
    fn peek_body_uses_theme_for_body_text_and_chrome() {
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        let mut app = app_with_message();

        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .expect("ui test draw should succeed");

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(33, 0)].fg, crate::theme::BORDER);
        assert_eq!(buffer[(36, 10)].fg, crate::theme::TEXT);
        assert_eq!(buffer[(36, 10)].bg, crate::theme::BASE);
    }
}
