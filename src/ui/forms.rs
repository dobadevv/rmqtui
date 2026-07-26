use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;
use crate::views::View;

pub fn draw_form(frame: &mut Frame, app: &App, area: Rect) {
    let title = match app.view() {
        View::NewQueue => "New Queue",
        View::NewExchange => "New Exchange",
        View::NewBinding => "New Binding",
        View::Publish => "Publish Message",
        _ => "Form",
    };

    let mut lines: Vec<Line> = Vec::new();
    if let Some(form) = app.form() {
        for (index, field) in form.fields().iter().enumerate() {
            let focused = index == form.focused();
            let marker = if focused { "> " } else { "  " };
            let label_style = if focused {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{marker}{}: ", field.label), label_style),
                Span::raw(field.input.value().to_string()),
            ]));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Tab/Shift-Tab move · Enter submit · Esc cancel",
        Style::default().fg(Color::DarkGray),
    )));

    let block = Block::default().borders(Borders::ALL).title(title);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

pub fn draw_confirm(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    if let Some(confirmation) = app.confirmation() {
        lines.push(Line::from(Span::styled(
            confirmation.prompt(),
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(format!("> {}", confirmation.typed())));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter confirm · Esc cancel",
        Style::default().fg(Color::DarkGray),
    )));

    let block = Block::default().borders(Borders::ALL).title("Confirm");
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
