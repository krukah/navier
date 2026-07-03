//! Application state and the main loop.
//!
//! The loop is Elm-shaped: draw → poll(100ms) → drain all pending events → handle. Venue reads are
//! on-demand REST snapshots cached on `App` and refreshed explicitly (startup + `r`), so `render`
//! stays synchronous while the async fetches happen between frames.

use crate::terminal::{Terminal, restore_terminal, setup_panic_handler, setup_terminal};
use crate::venue::{AccountSnapshot, RestingOrder, Venue};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, poll, read};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Row, Table};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The cockpit application: the venue seam plus cached read state and UI status.
pub(crate) struct App {
    venue: Arc<dyn Venue>,
    running: bool,
    status: Option<String>,
    snapshot: AccountSnapshot,
    mids: HashMap<String, f64>,
    resting: Vec<RestingOrder>,
}

impl App {
    /// Build the app around a venue, with empty caches (populated by the first refresh).
    pub(crate) fn new(venue: Arc<dyn Venue>) -> Self {
        Self {
            venue,
            running: true,
            status: None,
            snapshot: AccountSnapshot::default(),
            mids: HashMap::new(),
            resting: Vec::new(),
        }
    }

    /// Set up the terminal (and panic hook), run the loop, and always restore the terminal.
    pub(crate) async fn run(&mut self) -> Result<(), crate::TuiError> {
        setup_panic_handler();
        let mut terminal = setup_terminal()?;
        self.refresh().await;
        let result = self.main_loop(&mut terminal).await;
        restore_terminal(&mut terminal)?;
        result
    }

    async fn main_loop(&mut self, terminal: &mut Terminal) -> Result<(), crate::TuiError> {
        while self.running {
            terminal.draw(|frame| self.render(frame))?;
            if poll(Duration::from_millis(100))? {
                let mut refresh = false;
                loop {
                    if let Event::Key(key) = read()?
                        && key.kind == KeyEventKind::Press
                    {
                        refresh |= self.handle_key(key);
                    }
                    if !poll(Duration::ZERO)? {
                        break;
                    }
                }
                if refresh {
                    self.refresh().await;
                }
            }
        }
        Ok(())
    }

    /// Handle one keypress. Returns true when the caller should refresh venue reads afterward
    /// (kept out of the sync handler so `render`/input stay non-async).
    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.running = false;
            return false;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.running = false,
            KeyCode::Char('r') => return true,
            _ => {}
        }
        false
    }

    /// Re-pull mids, account snapshot, and resting orders, recording any failure in the status line.
    async fn refresh(&mut self) {
        match self.venue.mids().await {
            Ok(m) => self.mids = m,
            Err(e) => self.status = Some(format!("mids: {e}")),
        }
        match self.venue.snapshot().await {
            Ok(s) => self.snapshot = s,
            Err(e) => self.status = Some(format!("snapshot: {e}")),
        }
        match self.venue.resting().await {
            Ok(r) => self.resting = r,
            Err(e) => self.status = Some(format!("resting: {e}")),
        }
    }

    fn render(&self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(frame.area());
        self.render_header(frame, chunks[0]);
        self.render_body(frame, chunks[1]);
        self.render_footer(frame, chunks[2]);
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let ratio = self.snapshot.margin_ratio();
        let ratio_color = if ratio >= 0.8 {
            Color::Red
        } else if ratio >= 0.5 {
            Color::Yellow
        } else {
            Color::Green
        };
        let line = Line::from(vec![
            Span::raw(format!("value ${:>12.2}", self.snapshot.account_value())),
            Span::raw("   margin ratio "),
            Span::styled(
                format!("{:.1}%", ratio * 100.0),
                Style::default().fg(ratio_color).add_modifier(Modifier::BOLD),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(line).block(Block::default().borders(Borders::ALL).title(" account ")),
            area,
        );
    }

    fn render_body(&self, frame: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);
        self.render_positions(frame, cols[0]);
        self.render_resting(frame, cols[1]);
    }

    fn render_positions(&self, frame: &mut Frame, area: Rect) {
        let rows = self.snapshot.positions().iter().map(|p| {
            let mark = self.mids.get(p.coin()).copied().unwrap_or(p.entry_px());
            let pnl_color = if p.upnl() >= 0.0 {
                Color::Green
            } else {
                Color::Red
            };
            Row::new(vec![
                Span::raw(p.coin().to_string()),
                Span::raw(format!("{:+.4}", p.szi())),
                Span::raw(format!("{:.2}", p.entry_px())),
                Span::raw(format!("{mark:.2}")),
                Span::styled(format!("{:+.2}", p.upnl()), Style::default().fg(pnl_color)),
            ])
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
            Row::new(["coin", "size", "entry", "mark", "uPnL"])
                .style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .block(Block::default().borders(Borders::ALL).title(" positions "));
        frame.render_widget(table, area);
    }

    fn render_resting(&self, frame: &mut Frame, area: Rect) {
        let rows = self
            .resting
            .iter()
            .map(|o| Row::new(vec![o.coin().to_string(), format!("#{}", o.oid())]));
        let table = Table::new(rows, [Constraint::Length(6), Constraint::Min(8)])
            .header(
                Row::new(["coin", "oid"]).style(Style::default().add_modifier(Modifier::BOLD)),
            )
            .block(Block::default().borders(Borders::ALL).title(" resting "));
        frame.render_widget(table, area);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let text = match &self.status {
            Some(s) => s.clone(),
            None => "r refresh   q quit".to_string(),
        };
        frame.render_widget(
            Paragraph::new(text).style(Style::default().fg(Color::DarkGray)),
            area,
        );
    }
}
