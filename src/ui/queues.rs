use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Cell, Row, Table};

use crate::app::App;
use crate::rabbit::types::Queue;
use crate::theme::{self, CountKind};

/// Render the queues browse table into `area`. Depths are broker-sampled and may
/// lag (G6), so columns are labelled plainly, without "live" or "exact" claims.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let header = Row::new(["Name", "Ready", "Unacked", "Consumers", "State"]).style(
        Style::default()
            .fg(theme::QUEUES)
            .add_modifier(Modifier::BOLD),
    );

    let selected = app.queues_table_state().selected();
    let rows: Vec<Row> = app
        .filtered_queues()
        .iter()
        .enumerate()
        .map(|(index, queue)| row_for_queue(queue, Some(index) == selected))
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
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled("Queues", Style::default().fg(theme::QUEUES)))
                .style(Style::default().bg(theme::BASE)),
        )
        .row_highlight_style(Style::default().bg(theme::SELECTION))
        .highlight_symbol(Span::styled("▸ ", Style::default().fg(theme::QUEUES)));

    frame.render_stateful_widget(table, area, app.queues_table_state());
}

/// Build one queue row with semantic cell colors. The selected row's background
/// comes from `row_highlight_style`; only its name needs a distinct foreground.
fn row_for_queue(queue: &Queue, selected: bool) -> Row<'static> {
    let name_style = if selected {
        Style::default()
            .fg(theme::BRIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT)
    };
    Row::new([
        Cell::from(queue.name.clone()).style(name_style),
        Cell::from(queue.messages_ready.to_string())
            .style(theme::count_style(queue.messages_ready, CountKind::Ready)),
        Cell::from(queue.messages_unacknowledged.to_string()).style(theme::count_style(
            queue.messages_unacknowledged,
            CountKind::Unacked,
        )),
        Cell::from(queue.consumers.to_string())
            .style(theme::count_style(queue.consumers, CountKind::Consumers)),
        Cell::from(queue.state.clone()).style(theme::state_style(&queue.state)),
    ])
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

    #[test]
    fn selected_queue_uses_theme_highlight_colors() {
        let mut app = app_with_one_queue();
        let mut terminal =
            Terminal::new(TestBackend::new(80, 10)).expect("test terminal should initialize");

        terminal
            .draw(|frame| {
                let area = frame.area();
                draw(frame, &mut app, area);
            })
            .expect("ui test draw should succeed");

        let selected_name = &terminal.backend().buffer()[(3, 2)];
        assert_eq!(selected_name.fg, crate::theme::BRIGHT);
        assert_eq!(selected_name.bg, crate::theme::SELECTION);
    }
}
