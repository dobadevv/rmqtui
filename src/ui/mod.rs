use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::{App, ConnectionStatus};

/// Draw the whole screen: a bordered body placeholder and a one-line status bar.
/// Called every frame from the loop; must never `.await` or block (PLAN.md §4.2).
pub fn draw(frame: &mut Frame, app: &App) {
    let areas =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(frame.area());
    let body_area = areas[0];
    let status_area = areas[1];

    let body = Paragraph::new(format!("{} — press q to quit", app.view().title()))
        .block(Block::default().borders(Borders::ALL).title("rmqtui"));
    frame.render_widget(body, body_area);

    let status = Paragraph::new(Line::from(status_line(app)))
        .style(Style::default().bg(Color::DarkGray).fg(Color::White));
    frame.render_widget(status, status_area);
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
    if let Some(message) = app.status_message() {
        if !message.is_empty() {
            line.push_str(&format!("│ {message} "));
        }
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
}
