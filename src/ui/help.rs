use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::app::App;
use crate::theme;

/// One help section: a header and its key-description entries.
struct Section {
    header: &'static str,
    entries: &'static [(&'static str, &'static str)],
}

const SECTIONS: &[Section] = &[
    Section {
        header: "Browse",
        entries: &[
            ("1/2/3", "queues / exchanges / bindings"),
            ("Tab", "next browse view"),
            ("j/k", "move selection"),
            ("r", "refresh"),
            ("/", "filter current table"),
            ("Enter", "details"),
        ],
    },
    Section {
        header: "Manage",
        entries: &[
            ("n", "new queue, exchange, or binding (active browse view)"),
            ("d", "delete selected"),
            ("p", "purge selected queue"),
        ],
    },
    Section {
        header: "Messages",
        entries: &[
            ("P", "publish"),
            ("m", "peek without consuming"),
            ("t", "tail and consume"),
            ("Space", "pause tail rendering"),
            ("c", "clear message list"),
        ],
    },
    Section {
        header: "Global",
        entries: &[
            ("?", "help"),
            ("Esc", "back / cancel / stop tail"),
            ("q", "quit"),
        ],
    },
];

pub fn draw(frame: &mut Frame, _app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();

    for section in SECTIONS {
        lines.push(Line::from(Span::styled(
            section.header,
            Style::default()
                .fg(theme::EXCHANGES)
                .add_modifier(Modifier::BOLD),
        )));
        for (keys, description) in section.entries {
            lines.push(Line::from(vec![
                Span::styled(format!("  {keys:<7}"), Style::default().fg(theme::COUNT)),
                Span::styled(
                    (*description).to_string(),
                    Style::default().fg(theme::SUBTEXT1),
                ),
            ]));
        }
    }

    let help = Paragraph::new(lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER))
                .title(Span::styled(
                    "Help",
                    Style::default().fg(theme::KEY).add_modifier(Modifier::BOLD),
                ))
                .style(Style::default().bg(theme::BASE)),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(help, area);
}
