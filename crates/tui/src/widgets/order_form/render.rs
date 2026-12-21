//! Order-form rendering: reads state, draws labelled rows into a bordered block. Focused field is
//! highlighted; invalid fields turn red; the last submit outcome shows beneath.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::widgets::input::InputState;
use crate::widgets::order_form::{FormField, FormSubmitResult, OrderFormState};

impl OrderFormState {
    /// Draw the order form into `area`.
    pub(crate) fn render(&self, frame: &mut Frame, area: Rect) {
        let mut lines = vec![
            self.select_row(FormField::Coin, "coin", self.coin().label()),
            self.select_row(FormField::Side, "side", self.side().label()),
            self.text_row(FormField::Price, "price", self.price()),
            self.text_row(FormField::Size, "size", self.size()),
            self.select_row(FormField::Tif, "tif", self.tif().label()),
            self.select_row(FormField::ReduceOnly, "reduce", self.reduce_only().label()),
            Line::from(""),
        ];

        for err in self.errors() {
            lines.push(Line::from(Span::styled(format!("• {err}"), Style::default().fg(Color::Red))));
        }
        if let Some(result) = self.response() {
            let (text, color) = match result {
                FormSubmitResult::Ack(s) => (format!("✓ {s}"), Color::Green),
                FormSubmitResult::Error(s) => (format!("✗ {s}"), Color::Red),
            };
            lines.push(Line::from(Span::styled(text, Style::default().fg(color))));
        }

        let border = if self.focused() {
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

    fn label_span(&self, field: FormField, label: &str) -> Span<'static> {
        let focused = self.focused() && self.focused_field() == field;
        let marker = if focused { "> " } else { "  " };
        let style = if focused {
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        Span::styled(format!("{marker}{label:<7}"), style)
    }

    fn select_row(&self, field: FormField, label: &str, value: &str) -> Line<'static> {
        let focused = self.focused() && self.focused_field() == field;
        let value_style = if focused {
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        Line::from(vec![
            self.label_span(field, label),
            Span::styled(format!("[{value}]"), value_style),
        ])
    }

    fn text_row(&self, field: FormField, label: &str, input: &InputState) -> Line<'static> {
        let focused = self.focused() && self.focused_field() == field;
        let shown = if input.is_empty() {
            Span::styled(input.placeholder().to_string(), Style::default().fg(Color::DarkGray))
        } else {
            let color = if input.invalid().is_some() {
                Color::Red
            } else if focused {
                Color::White
            } else {
                Color::Gray
            };
            let text = if focused {
                Self::with_cursor(input.value(), input.cursor())
            } else {
                input.value().to_string()
            };
            Span::styled(text, Style::default().fg(color))
        };
        let mut spans = vec![self.label_span(field, label), shown];
        if let Some(reason) = input.invalid() {
            spans.push(Span::styled(format!("  ({reason})"), Style::default().fg(Color::Red)));
        }
        Line::from(spans)
    }

    /// Render the value with a visible caret at the cursor byte offset (fields are ASCII).
    fn with_cursor(value: &str, cursor: usize) -> String {
        let cursor = cursor.min(value.len());
        let (head, tail) = value.split_at(cursor);
        format!("{head}▏{tail}")
    }
}
