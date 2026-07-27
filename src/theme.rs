use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

use crate::app::{App, ConnectionStatus, StatusKind};
use crate::views::View;

// Chrome
pub const BASE: Color = Color::Rgb(30, 30, 46);
pub const MANTLE: Color = Color::Rgb(24, 24, 37);
pub const CRUST: Color = Color::Rgb(17, 17, 27);
pub const TEXT: Color = Color::Rgb(205, 214, 244);
pub const SUBTEXT: Color = Color::Rgb(166, 173, 200);
pub const DIM: Color = Color::Rgb(108, 112, 134);
pub const BORDER: Color = Color::Rgb(88, 91, 112);
pub const SURFACE0: Color = Color::Rgb(49, 50, 68);

// Semantic (subset used by the chrome)
pub const OK: Color = Color::Rgb(166, 227, 161);
pub const ERROR: Color = Color::Rgb(243, 139, 168);
pub const INFO: Color = Color::Rgb(137, 220, 235);
pub const QUEUES: Color = Color::Rgb(137, 180, 250);
pub const EXCHANGES: Color = Color::Rgb(203, 166, 247);
pub const BINDINGS: Color = Color::Rgb(148, 226, 213);
pub const SELECTION: Color = Color::Rgb(69, 71, 90);
pub const BRIGHT: Color = Color::Rgb(245, 224, 220);
pub const COUNT: Color = Color::Rgb(250, 179, 135);
pub const MAROON: Color = Color::Rgb(235, 160, 172);
pub const KEY: Color = Color::Rgb(249, 226, 175);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountKind {
    Ready,
    Unacked,
    Consumers,
}

/// Count coloring: zero is DIM; otherwise Ready→COUNT, Consumers→OK,
/// Unacked→ERROR.
pub fn count_style(value: u64, kind: CountKind) -> Style {
    if value == 0 {
        return Style::default().fg(DIM);
    }
    let color = match kind {
        CountKind::Ready => COUNT,
        CountKind::Consumers => OK,
        CountKind::Unacked => ERROR,
    };
    Style::default().fg(color)
}

/// Queue state coloring: "running" is OK, anything else is DIM.
pub fn state_style(state: &str) -> Style {
    if state == "running" {
        Style::default().fg(OK)
    } else {
        Style::default().fg(DIM)
    }
}

/// Exchange type coloring.
pub fn exchange_type_style(kind: &str) -> Style {
    let color = match kind {
        "direct" => QUEUES,
        "fanout" => COUNT,
        "topic" => OK,
        "headers" => KEY,
        _ => TEXT,
    };
    Style::default().fg(color)
}

/// Durable flag: yes→OK, no→MAROON.
pub fn durable_style(durable: bool) -> Style {
    Style::default().fg(if durable { OK } else { MAROON })
}

/// Non-durable boolean flags (auto-delete, internal): yes→OK, no→DIM.
pub fn flag_style(value: bool) -> Style {
    Style::default().fg(if value { OK } else { DIM })
}

/// Accent color for a view: browse views map to their entity color; every other
/// view uses INFO as a neutral chrome accent.
pub fn accent(view: View) -> Color {
    match view {
        View::Queues => QUEUES,
        View::Exchanges => EXCHANGES,
        View::Bindings => BINDINGS,
        _ => INFO,
    }
}

/// Styled spans for the status bar. Pure so it unit-tests without a terminal.
pub fn status_spans(app: &App) -> Vec<Span<'static>> {
    let mut spans = vec![
        Span::styled(
            format!(" {} ", app.view().title()),
            Style::default()
                .bg(accent(app.view()))
                .fg(CRUST)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];

    match app.connection() {
        ConnectionStatus::Connecting => {
            spans.push(Span::styled("connecting…", Style::default().fg(SUBTEXT)));
        }
        ConnectionStatus::Connected(version) => {
            spans.push(Span::styled(
                format!("● connected · RabbitMQ {version}"),
                Style::default().fg(OK),
            ));
        }
        ConnectionStatus::Disconnected(reason) => {
            spans.push(Span::styled(
                format!("✗ disconnected · {reason}"),
                Style::default().fg(ERROR),
            ));
        }
    }

    if let Some(message) = app.status_message()
        && !message.is_empty()
    {
        spans.push(Span::raw("  "));
        match app.status_kind() {
            Some(StatusKind::Error) => {
                spans.push(Span::styled(
                    " ✗ error ",
                    Style::default()
                        .bg(ERROR)
                        .fg(CRUST)
                        .add_modifier(Modifier::BOLD),
                ));
                spans.push(Span::styled(
                    format!(" {message}"),
                    Style::default().fg(ERROR),
                ));
            }
            _ => {
                spans.push(Span::styled(message.to_string(), Style::default().fg(OK)));
            }
        }
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use crate::app::App;
    use crate::rabbit::mgmt::MgmtClient;
    use crate::views::View;
    use tokio::sync::mpsc;

    fn app() -> App {
        let mgmt = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let (tx, _rx) = mpsc::channel(16);
        App::new(mgmt, tx)
    }

    #[test]
    fn accent_maps_browse_views_to_their_color() {
        assert_eq!(accent(View::Queues), QUEUES);
        assert_eq!(accent(View::Exchanges), EXCHANGES);
        assert_eq!(accent(View::Bindings), BINDINGS);
        assert_eq!(accent(View::Help), INFO);
    }

    #[test]
    fn status_spans_shows_connected_version_in_ok() {
        let mut app = app();
        app.handle_action(Action::Connected {
            version: "4.0.5".into(),
        });
        let text: String = status_spans(&app)
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert!(text.contains("connected"), "got: {text}");
        assert!(text.contains("4.0.5"), "got: {text}");
    }

    #[test]
    fn status_spans_marks_error_message() {
        let mut app = app();
        app.handle_action(Action::Error("boom".into()));
        let text: String = status_spans(&app)
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert!(text.contains("boom"), "got: {text}");
        assert!(text.contains('✗'), "got: {text}");
    }

    #[test]
    fn count_style_dims_zero_and_colors_by_kind() {
        assert_eq!(count_style(0, CountKind::Ready), Style::default().fg(DIM));
        assert_eq!(count_style(3, CountKind::Ready), Style::default().fg(COUNT));
        assert_eq!(
            count_style(3, CountKind::Consumers),
            Style::default().fg(OK)
        );
        assert_eq!(
            count_style(3, CountKind::Unacked),
            Style::default().fg(ERROR)
        );
    }

    #[test]
    fn state_style_greens_running_and_dims_others() {
        assert_eq!(state_style("running"), Style::default().fg(OK));
        assert_eq!(state_style("idle"), Style::default().fg(DIM));
    }

    #[test]
    fn exchange_type_style_maps_kinds() {
        assert_eq!(exchange_type_style("direct"), Style::default().fg(QUEUES));
        assert_eq!(exchange_type_style("fanout"), Style::default().fg(COUNT));
        assert_eq!(exchange_type_style("topic"), Style::default().fg(OK));
        assert_eq!(exchange_type_style("headers"), Style::default().fg(KEY));
        assert_eq!(exchange_type_style("weird"), Style::default().fg(TEXT));
    }

    #[test]
    fn durable_and_flag_styles() {
        assert_eq!(durable_style(true), Style::default().fg(OK));
        assert_eq!(durable_style(false), Style::default().fg(MAROON));
        assert_eq!(flag_style(true), Style::default().fg(OK));
        assert_eq!(flag_style(false), Style::default().fg(DIM));
    }
}
