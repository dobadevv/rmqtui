use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::app::App;

pub fn draw(frame: &mut Frame, _app: &App, area: Rect) {
    let lines = vec![
        Line::from(vec![Span::styled(
            "Help",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )]),
        Line::from(""),
        Line::from("Browse"),
        Line::from("  1/2/3  queues / exchanges / bindings"),
        Line::from("  Tab    next browse view       j/k    move selection"),
        Line::from("  r      refresh                /      filter current table"),
        Line::from("  Enter  details"),
        Line::from(""),
        Line::from("Manage"),
        Line::from("  n      new queue, exchange, or binding (active browse view)"),
        Line::from("  d      delete selected        p      purge selected queue"),
        Line::from(""),
        Line::from("Messages"),
        Line::from("  P      publish                m      peek without consuming"),
        Line::from("  t      tail and consume       Space  pause tail rendering"),
        Line::from("  c      clear message list"),
        Line::from(""),
        Line::from("Global"),
        Line::from("  ?      help                   Esc    back / cancel / stop tail"),
        Line::from("  q      quit"),
    ];

    let help = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title("Help"))
        .wrap(Wrap { trim: false });
    frame.render_widget(help, area);
}
