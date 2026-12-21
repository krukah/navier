//! Trading-screen rendering: order form beside the positions/resting tables, with a centered
//! confirm dialog overlaid in [`Mode::Confirm`]. Reads state; never mutates.

use std::collections::HashMap;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Row, Table};

use crate::screens::trading::{Mode, Panel, TradingState};
use crate::venue::{AccountSnapshot, RestingOrder};

impl TradingState {
    /// Draw the trading screen.
    pub(crate) fn render(
        &self,
        frame: &mut Frame,
        area: Rect,
        snapshot: &AccountSnapshot,
        mids: &HashMap<String, f64>,
        resting: &[RestingOrder],
    ) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(area);
        self.order_form().render(frame, cols[0]);

        let right = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(cols[1]);
        self.render_positions(frame, right[0], snapshot, mids);
        self.render_resting(frame, right[1], resting);

        if self.mode() == Mode::Confirm {
            self.render_confirm(frame, area);
        }
    }

    fn panel_border(focused: bool) -> Style {
        if focused {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        }
    }

    fn render_positions(&self, frame: &mut Frame, area: Rect, snapshot: &AccountSnapshot, mids: &HashMap<String, f64>) {
        let focused = self.panel() == Panel::Positions;
        let rows = snapshot.positions().iter().enumerate().map(|(i, p)| {
            let mark = mids.get(p.coin()).copied().unwrap_or(p.entry_px());
            let pnl_color = if p.upnl() >= 0.0 { Color::Green } else { Color::Red };
            let row = Row::new(vec![
                Span::raw(p.coin().to_string()),
                Span::raw(format!("{:+.4}", p.szi())),
                Span::raw(format!("{:.2}", p.entry_px())),
                Span::raw(format!("{mark:.2}")),
                Span::styled(format!("{:+.2}", p.upnl()), Style::default().fg(pnl_color)),
            ]);
            if focused && i == self.positions_sel() {
                row.style(Style::default().add_modifier(Modifier::REVERSED))
            } else {
                row
            }
        });
        let table = Table::new(
            rows,
            [
                Constraint::Length(6),
                Constraint::Length(12),
                Constraint::Length(11),
                Constraint::Length(11),
                Constraint::Length(11),
            ],
        )
        .header(
            Row::new(["coin", "size", "entry", "mark", "uPnL"]).style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Self::panel_border(focused))
                .title(" positions "),
        );
        frame.render_widget(table, area);
    }

    fn render_resting(&self, frame: &mut Frame, area: Rect, resting: &[RestingOrder]) {
        let focused = self.panel() == Panel::Resting;
        let rows = resting.iter().enumerate().map(|(i, o)| {
            let row = Row::new(vec![o.coin().to_string(), format!("#{}", o.oid())]);
            if focused && i == self.resting_sel() {
                row.style(Style::default().add_modifier(Modifier::REVERSED))
            } else {
                row
            }
        });
        let table = Table::new(rows, [Constraint::Length(6), Constraint::Min(8)])
            .header(Row::new(["coin", "oid"]).style(Style::default().add_modifier(Modifier::BOLD)))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Self::panel_border(focused))
                    .title(" resting  (c cancel) "),
            );
        frame.render_widget(table, area);
    }

    fn render_confirm(&self, frame: &mut Frame, area: Rect) {
        let Some(pending) = self.pending() else {
            return;
        };
        let popup = Self::centered(area, 60, 7);
        frame.render_widget(Clear, popup);
        let lines = vec![
            Line::from(Span::styled(pending.summary(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD))),
            Line::from(""),
            Line::from(Span::styled("Enter confirm    Esc cancel", Style::default().fg(Color::Gray))),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .alignment(ratatui::layout::Alignment::Center)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Yellow))
                        .title(" confirm "),
                ),
            popup,
        );
    }

    /// A centered rectangle `w`×`h` (columns×rows) within `area`, clamped to fit.
    fn centered(area: Rect, w: u16, h: u16) -> Rect {
        let w = w.min(area.width);
        let h = h.min(area.height);
        let x = area.x + (area.width - w) / 2;
        let y = area.y + (area.height - h) / 2;
        Rect::new(x, y, w, h)
    }
}
