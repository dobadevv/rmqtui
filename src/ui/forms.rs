use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;
use crate::theme;
use crate::views::View;

pub fn draw_form(frame: &mut Frame, app: &App, area: Rect) {
    let title = match app.view() {
        View::NewQueue => "New Queue",
        View::NewExchange => "New Exchange",
        View::NewBinding => "New Binding",
        View::Publish => "Publish Message",
        _ => "Form",
    };
    let accent = theme::form_accent(app.view());

    let mut lines: Vec<Line> = Vec::new();
    if let Some(form) = app.form() {
        for (index, field) in form.fields().iter().enumerate() {
            let focused = index == form.focused();
            let marker = if focused {
                Span::styled("▸ ", Style::default().fg(accent))
            } else {
                Span::raw("  ")
            };
            let label_style = Style::default().fg(theme::KEY).add_modifier(Modifier::BOLD);
            let row = Line::from(vec![
                marker,
                Span::styled(format!("{}: ", field.label), label_style),
                Span::styled(
                    field.input.value().to_string(),
                    Style::default().fg(theme::TEXT),
                ),
            ]);
            let row = if focused {
                row.style(Style::default().bg(theme::SURFACE0))
            } else {
                row
            };
            lines.push(row);
        }
    }
    lines.push(Line::from(""));
    lines.push(hint_line());

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER))
        .title(Span::styled(title, Style::default().fg(accent)))
        .style(Style::default().bg(theme::BASE));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn hint_line() -> Line<'static> {
    Line::from(vec![
        Span::styled("Tab/Shift-Tab move · ", Style::default().fg(theme::DIM)),
        Span::styled("Enter", Style::default().fg(theme::OK)),
        Span::styled(" submit · ", Style::default().fg(theme::DIM)),
        Span::styled("Esc", Style::default().fg(theme::ERROR)),
        Span::styled(" cancel", Style::default().fg(theme::DIM)),
    ])
}

pub fn draw_confirm(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    if let Some(confirmation) = app.confirmation() {
        lines.push(Line::from(Span::styled(
            confirmation.prompt(),
            Style::default()
                .fg(theme::ERROR)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("▸ ", Style::default().fg(theme::ERROR)),
            Span::styled(
                confirmation.typed().to_string(),
                Style::default().fg(theme::TEXT),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Enter", Style::default().fg(theme::OK)),
        Span::styled(" confirm · ", Style::default().fg(theme::DIM)),
        Span::styled("Esc", Style::default().fg(theme::ERROR)),
        Span::styled(" cancel", Style::default().fg(theme::DIM)),
    ]));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER))
        .title(Span::styled("Confirm", Style::default().fg(theme::ERROR)))
        .style(Style::default().bg(theme::BASE));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
