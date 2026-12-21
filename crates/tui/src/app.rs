//! Application state and the main loop.
//!
//! The loop is Elm-shaped: draw → poll(100ms) → drain all pending events → handle. Venue reads are
//! on-demand REST snapshots cached on `App` and refreshed explicitly (startup, `r`, and after every
//! live action), so `render` stays synchronous while the async fetches happen between frames. Input
//! handlers are pure; anything needing the network returns a [`Step`] the loop runs afterward.

use crate::screens::trading::{self, Mode, Panel, Pending, TradingState, render_trading};
use crate::terminal::{Terminal, restore_terminal, setup_panic_handler, setup_terminal};
use crate::venue::{AccountSnapshot, RestingOrder, Venue};
use crate::widgets::order_form::{self, FormSubmitResult};
use base::Universe;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, poll, read};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// What the sync input handler asks the (async) loop to do after handling a key.
enum Step {
    /// Nothing further.
    None,
    /// Re-pull venue reads.
    Refresh,
    /// Execute the staged confirm action, then refresh.
    Execute,
}

/// The cockpit application: the venue seam, cached reads, and the trading screen.
pub(crate) struct App {
    venue: Arc<dyn Venue>,
    universe: Universe,
    running: bool,
    status: Option<String>,
    snapshot: AccountSnapshot,
    mids: HashMap<String, f64>,
    resting: Vec<RestingOrder>,
    trading: TradingState,
}

impl App {
    /// Build the app around a venue, with empty caches (populated by the first refresh).
    pub(crate) fn new(venue: Arc<dyn Venue>) -> Self {
        let universe = venue.universe().clone();
        let trading = TradingState::new(&universe);
        Self {
            venue,
            universe,
            running: true,
            status: None,
            snapshot: AccountSnapshot::default(),
            mids: HashMap::new(),
            resting: Vec::new(),
            trading,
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
                let mut step = Step::None;
                loop {
                    if let Event::Key(key) = read()?
                        && key.kind == KeyEventKind::Press
                    {
                        step = self.handle_key(key);
                    }
                    if !poll(Duration::ZERO)? {
                        break;
                    }
                }
                match step {
                    Step::None => {}
                    Step::Refresh => self.refresh().await,
                    Step::Execute => self.execute().await,
                }
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent) -> Step {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.running = false;
            return Step::None;
        }
        if self.trading.mode() == Mode::Confirm {
            match key.code {
                KeyCode::Enter => return Step::Execute,
                KeyCode::Esc => trading::cancel_confirm(&mut self.trading),
                _ => {}
            }
            return Step::None;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                self.running = false;
                Step::None
            }
            KeyCode::Char('r') => Step::Refresh,
            KeyCode::Tab => {
                trading::next_panel(&mut self.trading);
                Step::None
            }
            KeyCode::BackTab => {
                trading::previous_panel(&mut self.trading);
                Step::None
            }
            _ => self.handle_panel_key(key),
        }
    }

    fn handle_panel_key(&mut self, key: KeyEvent) -> Step {
        match self.trading.panel() {
            Panel::Order => self.handle_order_key(key),
            Panel::Positions => {
                let n = self.snapshot.positions().len();
                match key.code {
                    KeyCode::Up => trading::positions_prev(&mut self.trading, n),
                    KeyCode::Down => trading::positions_next(&mut self.trading, n),
                    _ => {}
                }
                Step::None
            }
            Panel::Resting => {
                let n = self.resting.len();
                match key.code {
                    KeyCode::Up => trading::resting_prev(&mut self.trading, n),
                    KeyCode::Down => trading::resting_next(&mut self.trading, n),
                    KeyCode::Char('c') | KeyCode::Enter => {
                        trading::stage_cancel(&mut self.trading, &self.resting);
                    }
                    _ => {}
                }
                Step::None
            }
        }
    }

    fn handle_order_key(&mut self, key: KeyEvent) -> Step {
        let form = self.trading.order_form();
        match key.code {
            KeyCode::Up => order_form::previous_field(self.form_mut()),
            KeyCode::Down => order_form::next_field(self.form_mut()),
            KeyCode::Enter if form.is_on_last_field() => {
                // Validate + stage; the confirm dialog is the actual fire trigger.
                trading::stage_submit(&mut self.trading, &self.universe);
            }
            KeyCode::Enter => order_form::next_field(self.form_mut()),
            KeyCode::Backspace if has_modifier(&key) => order_form::clear_field(self.form_mut()),
            KeyCode::Backspace => order_form::backspace(self.form_mut()),
            KeyCode::Delete => order_form::delete(self.form_mut()),
            KeyCode::Left => order_form::move_left(self.form_mut()),
            KeyCode::Right => order_form::move_right(self.form_mut()),
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER) =>
            {
                order_form::input_char(self.form_mut(), c)
            }
            _ => {}
        }
        Step::None
    }

    fn form_mut(&mut self) -> &mut crate::widgets::order_form::OrderFormState {
        self.trading.order_form_mut()
    }

    /// Execute the staged submit/cancel, record the outcome, and re-pull reads.
    async fn execute(&mut self) {
        match trading::take_pending(&mut self.trading) {
            Some(Pending::Submit(order)) => {
                let result = match self.venue.submit(&order).await {
                    Ok(ack) => FormSubmitResult::Ack(ack),
                    Err(e) => FormSubmitResult::Error(e.to_string()),
                };
                trading::set_submit_result(&mut self.trading, result);
            }
            Some(Pending::Cancel { coin, oid }) => {
                self.status = Some(match self.venue.cancel(&coin, oid).await {
                    Ok(ack) => ack,
                    Err(e) => e.to_string(),
                });
            }
            None => {}
        }
        self.refresh().await;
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
        render_trading(
            frame,
            chunks[1],
            &self.trading,
            &self.snapshot,
            &self.mids,
            &self.resting,
        );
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
                Style::default()
                    .fg(ratio_color)
                    .add_modifier(Modifier::BOLD),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(line).block(Block::default().borders(Borders::ALL).title(" account ")),
            area,
        );
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let hint = match self.trading.mode() {
            Mode::Confirm => "Enter confirm   Esc cancel",
            Mode::Edit => {
                "Tab panel   ↑↓ move   Enter submit/next   c cancel order   r refresh   q quit"
            }
        };
        let text = match &self.status {
            Some(s) => format!("{s}    {hint}"),
            None => hint.to_string(),
        };
        frame.render_widget(
            Paragraph::new(text).style(Style::default().fg(Color::DarkGray)),
            area,
        );
    }
}

fn has_modifier(key: &KeyEvent) -> bool {
    key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT)
}
