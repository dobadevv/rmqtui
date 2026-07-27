use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::{App, DetailTarget};
use crate::rabbit::types::{Binding, Exchange, Queue};
use crate::theme;

/// Render the snapshotted row. The scroll offset is owned by `App`.
pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let lines = match app.detail() {
        Some(DetailTarget::Queue(queue)) => queue_lines(queue, app.bindings()),
        Some(DetailTarget::Exchange(exchange)) => exchange_lines(exchange, app.bindings()),
        Some(DetailTarget::Binding(binding)) => binding_lines(binding),
        None => vec![Line::from("no selection")],
    };
    let paragraph = Paragraph::new(lines)
        .style(Style::default().fg(theme::TEXT).bg(theme::BASE))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled(
                    detail_title(app.detail()),
                    Style::default().fg(theme::INFO),
                ))
                .style(Style::default().fg(theme::TEXT).bg(theme::BASE)),
        )
        .scroll((app.detail_scroll(), 0));
    frame.render_widget(paragraph, area);
}

fn detail_title(target: Option<&DetailTarget>) -> String {
    match target {
        Some(DetailTarget::Queue(queue)) => format!("Queue - {}", queue.name),
        Some(DetailTarget::Exchange(exchange)) => {
            format!("Exchange - {}", display_name(&exchange.name))
        }
        Some(DetailTarget::Binding(binding)) => {
            format!(
                "Binding - {} -> {}",
                display_name(&binding.source),
                binding.destination
            )
        }
        None => "Detail".to_string(),
    }
}

fn queue_lines(queue: &Queue, bindings: &[Binding]) -> Vec<Line<'static>> {
    let mut lines = vec![
        field("Name", display_name(&queue.name)),
        field("Vhost", queue.vhost.clone()),
        field("Durable", yes_no(queue.durable)),
        field("State", queue.state.clone()),
        field("Ready", queue.messages_ready.to_string()),
        field("Unacked", queue.messages_unacknowledged.to_string()),
        field("Consumers", queue.consumers.to_string()),
        Line::from(""),
        section("Arguments"),
    ];
    lines.extend(arguments_lines(&queue.arguments));
    lines.push(Line::from(""));
    lines.push(section("Bindings"));
    let related: Vec<&Binding> = bindings
        .iter()
        .filter(|binding| binding.destination == queue.name && binding.destination_type == "queue")
        .collect();
    lines.extend(binding_summary_lines(&related));
    lines
}

fn exchange_lines(exchange: &Exchange, bindings: &[Binding]) -> Vec<Line<'static>> {
    let mut lines = vec![
        field("Name", display_name(&exchange.name)),
        field("Vhost", exchange.vhost.clone()),
        field("Type", exchange.kind.clone()),
        field("Durable", yes_no(exchange.durable)),
        field("Auto-delete", yes_no(exchange.auto_delete)),
        field("Internal", yes_no(exchange.internal)),
        Line::from(""),
        section("Arguments"),
    ];
    lines.extend(arguments_lines(&exchange.arguments));
    lines.push(Line::from(""));
    lines.push(section("Bindings"));
    let related: Vec<&Binding> = bindings
        .iter()
        .filter(|binding| binding.source == exchange.name)
        .collect();
    lines.extend(binding_summary_lines(&related));
    lines
}

fn binding_lines(binding: &Binding) -> Vec<Line<'static>> {
    let mut lines = vec![
        field("Source", display_name(&binding.source)),
        field("Destination", binding.destination.clone()),
        field("Type", binding.destination_type.clone()),
        field("Routing key", routing_key(&binding.routing_key)),
        Line::from(""),
        section("Arguments"),
    ];
    lines.extend(arguments_lines(&binding.arguments));
    lines
}

fn arguments_lines(arguments: &serde_json::Value) -> Vec<Line<'static>> {
    if is_empty_arguments(arguments) {
        return vec![Line::from(Span::styled(
            "  (none)",
            Style::default().fg(theme::DIM),
        ))];
    }
    match serde_json::to_string_pretty(arguments) {
        Ok(text) => text
            .lines()
            .map(|line| Line::from(theme::json_line_spans(&format!("  {line}"))))
            .collect(),
        Err(_) => vec![Line::from(Span::styled(
            "  (unrenderable)",
            Style::default().fg(theme::DIM),
        ))],
    }
}

fn binding_summary_lines(bindings: &[&Binding]) -> Vec<Line<'static>> {
    if bindings.is_empty() {
        return vec![Line::from(Span::styled(
            "  (none)",
            Style::default().fg(theme::DIM),
        ))];
    }
    bindings
        .iter()
        .map(|binding| {
            Line::from(vec![
                Span::styled(
                    format!("  {} ", display_name(&binding.source)),
                    Style::default().fg(theme::TEXT),
                ),
                Span::styled("-[", Style::default().fg(theme::DIM)),
                Span::styled(
                    routing_key(&binding.routing_key),
                    Style::default().fg(theme::KEY),
                ),
                Span::styled("]→ ", Style::default().fg(theme::DIM)),
                Span::styled(
                    binding.destination.clone(),
                    Style::default().fg(theme::TEXT),
                ),
            ])
        })
        .collect()
}

fn is_empty_arguments(arguments: &serde_json::Value) -> bool {
    arguments.is_null()
        || arguments
            .as_object()
            .map(|object| object.is_empty())
            .unwrap_or(false)
}

fn field(label: &str, value: impl Into<String>) -> Line<'static> {
    theme::field_line(
        label,
        Span::styled(value.into(), Style::default().fg(theme::TEXT)),
    )
}

fn section(title: &str) -> Line<'static> {
    theme::section_line(title)
}

/// The default exchange has an empty name; show it as "(default)".
fn display_name(name: &str) -> String {
    if name.is_empty() {
        "(default)".to_string()
    } else {
        name.to_string()
    }
}

fn routing_key(key: &str) -> String {
    if key.is_empty() {
        "(no key)".to_string()
    } else {
        key.to_string()
    }
}

fn yes_no(value: bool) -> String {
    if value {
        "yes".to_string()
    } else {
        "no".to_string()
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::rabbit::types::{Binding, Queue};
    use crossterm::event::{KeyCode, KeyEvent};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tokio::sync::mpsc;

    fn queue_with_ttl() -> Queue {
        Queue {
            name: "orders".into(),
            vhost: "/".into(),
            durable: true,
            messages_ready: 7,
            messages_unacknowledged: 0,
            consumers: 2,
            state: "running".into(),
            arguments: serde_json::json!({ "x-message-ttl": 60000 }),
        }
    }

    fn binding_to_orders() -> Binding {
        Binding {
            source: "events".into(),
            destination: "orders".into(),
            destination_type: "queue".into(),
            routing_key: "order.*".into(),
            arguments: serde_json::Value::Null,
        }
    }

    fn app_showing_queue_detail() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(Action::QueuesLoaded(vec![queue_with_ttl()]));
        app.handle_action(Action::BindingsLoaded(vec![binding_to_orders()]));
        app.handle_key(KeyEvent::from(KeyCode::Enter));
        app
    }

    fn rendered_text(app: &App) -> String {
        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("test terminal should initialize");
        terminal
            .draw(|frame| {
                let area = frame.area();
                super::draw(frame, app, area);
            })
            .expect("ui test draw should succeed");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn renders_queue_fields_and_arguments() {
        let app = app_showing_queue_detail();
        let text = rendered_text(&app);
        assert!(text.contains("orders"), "missing queue name: {text}");
        assert!(text.contains("Durable"), "missing Durable label: {text}");
        assert!(
            text.contains("Arguments"),
            "missing Arguments section: {text}"
        );
        assert!(
            text.contains("x-message-ttl"),
            "missing argument key: {text}"
        );
    }

    #[test]
    fn renders_the_queues_bindings() {
        let app = app_showing_queue_detail();
        let text = rendered_text(&app);
        assert!(
            text.contains("Bindings"),
            "missing Bindings section: {text}"
        );
        assert!(text.contains("events"), "missing binding source: {text}");
        assert!(text.contains("order.*"), "missing routing key: {text}");
    }

    #[test]
    fn detail_uses_theme_for_fallback_text_and_chrome() {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let app = App::new(mgmt, tx);
        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("test terminal should initialize");

        terminal
            .draw(|frame| {
                let area = frame.area();
                super::draw(frame, &app, area);
            })
            .expect("detail should render");

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].fg, crate::theme::BORDER);
        assert_eq!(buffer[(1, 1)].fg, crate::theme::TEXT);
        assert_eq!(buffer[(1, 1)].bg, crate::theme::BASE);
    }
}
