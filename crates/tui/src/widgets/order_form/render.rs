//! Order-form rendering: reads state, draws labelled rows into a bordered block. Focused field is
//! highlighted; invalid fields turn red; the last submit outcome shows beneath.

use super::model::{FormField, FormSubmitResult, OrderFormState};
use crate::widgets::input::InputState;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

/// Draw the order form into `area`.
pub(crate) fn render_order_form(frame: &mut Frame, area: Rect, state: &OrderFormState) {
    let mut lines = vec![
        select_row(state, FormField::Coin, "coin", state.coin().label()),
        select_row(state, FormField::Side, "side", state.side().label()),
        text_row(state, FormField::Price, "price", state.price()),
        text_row(state, FormField::Size, "size", state.size()),
        select_row(state, FormField::Tif, "tif", state.tif().label()),
        select_row(
            state,
            FormField::ReduceOnly,
            "reduce",
            state.reduce_only().label(),
        ),
        Line::from(""),
    ];

    for err in state.errors() {
        lines.push(Line::from(Span::styled(
            format!("• {err}"),
            Style::default().fg(Color::Red),
        )));
    }
    if let Some(result) = state.response() {
        let (text, color) = match result {
            FormSubmitResult::Ack(s) => (format!("✓ {s}"), Color::Green),
            FormSubmitResult::Error(s) => (format!("✗ {s}"), Color::Red),
        };
        lines.push(Line::from(Span::styled(text, Style::default().fg(color))));
    }

    let border = if state.focused() {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(" order "),
        ),
        area,
    );
}

fn label_span(state: &OrderFormState, field: FormField, label: &str) -> Span<'static> {
    let focused = state.focused() && state.focused_field() == field;
    let marker = if focused { "> " } else { "  " };
    let style = if focused {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    Span::styled(format!("{marker}{label:<7}"), style)
}

fn select_row(state: &OrderFormState, field: FormField, label: &str, value: &str) -> Line<'static> {
    let focused = state.focused() && state.focused_field() == field;
    let value_style = if focused {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    Line::from(vec![
        label_span(state, field, label),
        Span::styled(format!("[{value}]"), value_style),
    ])
}

fn text_row(
    state: &OrderFormState,
    field: FormField,
    label: &str,
    input: &InputState,
) -> Line<'static> {
    let focused = state.focused() && state.focused_field() == field;
    let shown = if input.is_empty() {
        Span::styled(
            input.placeholder().to_string(),
            Style::default().fg(Color::DarkGray),
        )
    } else {
        let color = if input.invalid().is_some() {
            Color::Red
        } else if focused {
            Color::White
        } else {
            Color::Gray
        };
        let text = if focused {
            with_cursor(input.value(), input.cursor())
        } else {
            input.value().to_string()
        };
        Span::styled(text, Style::default().fg(color))
    };
    let mut spans = vec![label_span(state, field, label), shown];
    if let Some(reason) = input.invalid() {
        spans.push(Span::styled(
            format!("  ({reason})"),
            Style::default().fg(Color::Red),
        ));
    }
    Line::from(spans)
}

/// Render the value with a visible caret at the cursor byte offset (fields are ASCII).
fn with_cursor(value: &str, cursor: usize) -> String {
    let cursor = cursor.min(value.len());
    let (head, tail) = value.split_at(cursor);
    format!("{head}▏{tail}")
}
