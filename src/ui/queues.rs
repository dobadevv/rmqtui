use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, Borders, Row, Table};

use crate::app::App;

/// Render the queues browse table into `area`. Depths are broker-sampled and may
/// lag (G6), so columns are labelled plainly, without "live" or "exact" claims.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let header = Row::new(["Name", "Ready", "Unacked", "Consumers", "State"])
        .style(Style::default().add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .filtered_queues()
        .iter()
        .map(|queue| {
            Row::new([
                queue.name.clone(),
                queue.messages_ready.to_string(),
                queue.messages_unacknowledged.to_string(),
                queue.consumers.to_string(),
                queue.state.clone(),
            ])
        })
        .collect();

    let widths = [
        Constraint::Min(20),
        Constraint::Length(7),
        Constraint::Length(9),
        Constraint::Length(11),
        Constraint::Length(10),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(Block::default().borders(Borders::ALL).title("Queues"))
        .row_highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("▶ ");

    frame.render_stateful_widget(table, area, app.queues_table_state());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::rabbit::types::Queue;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tokio::sync::mpsc;

    fn app_with_one_queue() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(Action::QueuesLoaded(vec![Queue {
            name: "orders".into(),
            vhost: "/".into(),
            durable: true,
            messages_ready: 7,
            messages_unacknowledged: 0,
            consumers: 2,
            state: "running".into(),
            arguments: serde_json::Value::Null,
        }]));
        app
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
    fn renders_the_header_columns() {
        let mut app = app_with_one_queue();
        let text = rendered_text(&mut app);
        assert!(text.contains("Name"), "missing Name header: {text}");
        assert!(text.contains("Ready"), "missing Ready header: {text}");
        assert!(text.contains("Unacked"), "missing Unacked header: {text}");
        assert!(
            text.contains("Consumers"),
            "missing Consumers header: {text}"
        );
        assert!(text.contains("State"), "missing State header: {text}");
    }

    #[test]
    fn renders_a_queue_row_with_its_counts() {
        let mut app = app_with_one_queue();
        let text = rendered_text(&mut app);
        assert!(text.contains("orders"), "missing queue name: {text}");
        assert!(text.contains("running"), "missing state: {text}");
        assert!(text.contains('7'), "missing ready count: {text}");
    }
}
