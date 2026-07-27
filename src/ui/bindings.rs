use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Cell, Row, Table};

use crate::app::App;
use crate::rabbit::types::Binding;
use crate::theme;

/// Render the bindings browse table into `area`.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let header = Row::new(["Source", "Destination", "Type", "Routing key"]).style(
        Style::default()
            .fg(theme::BINDINGS)
            .add_modifier(Modifier::BOLD),
    );

    let selected = app.bindings_table_state().selected();
    let rows: Vec<Row> = app
        .filtered_bindings()
        .iter()
        .enumerate()
        .map(|(index, binding)| row_for_binding(binding, Some(index) == selected))
        .collect();

    let widths = [
        Constraint::Min(16),
        Constraint::Min(16),
        Constraint::Length(8),
        Constraint::Min(12),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled(
                    "Bindings",
                    Style::default().fg(theme::BINDINGS),
                ))
                .style(Style::default().bg(theme::BASE)),
        )
        .row_highlight_style(Style::default().bg(theme::SELECTION))
        .highlight_symbol(Span::styled("▸ ", Style::default().fg(theme::BINDINGS)));

    frame.render_stateful_widget(table, area, app.bindings_table_state());
}

fn row_for_binding(binding: &Binding, selected: bool) -> Row<'static> {
    let is_default = binding.source.is_empty();
    let source_style = if is_default {
        Style::default()
            .fg(theme::SUBTEXT)
            .add_modifier(Modifier::ITALIC)
    } else if selected {
        Style::default()
            .fg(theme::BRIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT)
    };
    let type_style = if binding.destination_type == "queue" {
        Style::default().fg(theme::INFO)
    } else {
        Style::default().fg(theme::TEXT)
    };
    Row::new([
        Cell::from(display_source(&binding.source)).style(source_style),
        Cell::from(binding.destination.clone()).style(Style::default().fg(theme::TEXT)),
        Cell::from(binding.destination_type.clone()).style(type_style),
        Cell::from(binding.routing_key.clone()).style(Style::default().fg(theme::KEY)),
    ])
}

/// A binding from the default exchange has an empty source; show "(default)".
fn display_source(source: &str) -> String {
    if source.is_empty() {
        "(default)".to_string()
    } else {
        source.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::rabbit::types::Binding;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tokio::sync::mpsc;

    fn app_with_bindings(bindings: Vec<Binding>) -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(Action::BindingsLoaded(bindings));
        app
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

    fn rendered_text(app: &mut App) -> String {
        let mut terminal =
            Terminal::new(TestBackend::new(80, 10)).expect("test terminal should initialize");
        terminal
            .draw(|frame| {
                let area = frame.area();
                draw(frame, app, area);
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
    fn renders_the_header_and_a_row() {
        let mut app = app_with_bindings(vec![binding("events", "orders", "order.*")]);
        let text = rendered_text(&mut app);
        assert!(text.contains("Source"), "missing Source header: {text}");
        assert!(
            text.contains("Destination"),
            "missing Destination header: {text}"
        );
        assert!(text.contains("events"), "missing source: {text}");
        assert!(text.contains("orders"), "missing destination: {text}");
        assert!(text.contains("order.*"), "missing routing key: {text}");
    }

    #[test]
    fn renders_the_default_exchange_source() {
        let mut app = app_with_bindings(vec![binding("", "orders", "orders")]);
        let text = rendered_text(&mut app);
        assert!(
            text.contains("(default)"),
            "empty source not labelled: {text}"
        );
    }
}
