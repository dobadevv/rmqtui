use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Cell, Row, Table};

use crate::app::App;
use crate::rabbit::types::Exchange;
use crate::theme;

/// Render the exchanges browse table into `area`.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let header = Row::new(["Name", "Type", "Durable", "Auto-delete", "Internal"]).style(
        Style::default()
            .fg(theme::EXCHANGES)
            .add_modifier(Modifier::BOLD),
    );

    let selected = app.exchanges_table_state().selected();
    let rows: Vec<Row> = app
        .filtered_exchanges()
        .iter()
        .enumerate()
        .map(|(index, exchange)| row_for_exchange(exchange, Some(index) == selected))
        .collect();

    let widths = [
        Constraint::Min(20),
        Constraint::Length(8),
        Constraint::Length(8),
        Constraint::Length(11),
        Constraint::Length(9),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled(
                    "Exchanges",
                    Style::default().fg(theme::EXCHANGES),
                ))
                .style(Style::default().bg(theme::BASE)),
        )
        .row_highlight_style(Style::default().bg(theme::SELECTION))
        .highlight_symbol(Span::styled("▸ ", Style::default().fg(theme::EXCHANGES)));

    frame.render_stateful_widget(table, area, app.exchanges_table_state());
}

fn row_for_exchange(exchange: &Exchange, selected: bool) -> Row<'static> {
    let name_style = if selected {
        Style::default()
            .fg(theme::BRIGHT)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT)
    };
    Row::new([
        Cell::from(display_name(&exchange.name)).style(name_style),
        Cell::from(exchange.kind.clone()).style(theme::exchange_type_style(&exchange.kind)),
        Cell::from(yes_no(exchange.durable)).style(theme::durable_style(exchange.durable)),
        Cell::from(yes_no(exchange.auto_delete)).style(theme::flag_style(exchange.auto_delete)),
        Cell::from(yes_no(exchange.internal)).style(theme::flag_style(exchange.internal)),
    ])
}

/// The default exchange has an empty name; show it as "(default)".
fn display_name(name: &str) -> String {
    if name.is_empty() {
        "(default)".to_string()
    } else {
        name.to_string()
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
    use super::*;
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::rabbit::types::Exchange;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tokio::sync::mpsc;

    fn app_with_exchanges(exchanges: Vec<Exchange>) -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        let mut app = App::new(mgmt, tx);
        app.handle_action(Action::ExchangesLoaded(exchanges));
        app
    }

    fn exchange(name: &str, kind: &str) -> Exchange {
        Exchange {
            name: name.into(),
            vhost: "/".into(),
            kind: kind.into(),
            durable: true,
            auto_delete: false,
            internal: false,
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
        let mut app = app_with_exchanges(vec![exchange("events", "topic")]);
        let text = rendered_text(&mut app);
        assert!(text.contains("Name"), "missing Name header: {text}");
        assert!(text.contains("Type"), "missing Type header: {text}");
        assert!(text.contains("events"), "missing exchange name: {text}");
        assert!(text.contains("topic"), "missing exchange type: {text}");
    }

    #[test]
    fn renders_the_empty_name_as_default() {
        let mut app = app_with_exchanges(vec![exchange("", "direct")]);
        let text = rendered_text(&mut app);
        assert!(
            text.contains("(default)"),
            "empty name not labelled: {text}"
        );
    }
}
