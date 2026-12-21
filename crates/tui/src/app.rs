//! Application state and the main loop.
//!
//! The loop is Elm-shaped: draw → poll(100ms) → drain all pending events → handle. Venue reads are
//! on-demand REST snapshots cached on `App` and refreshed explicitly (startup, `r`, and after every
//! live action), so `render` stays synchronous while the async fetches happen between frames. Input
//! handlers are pure; anything needing the network returns a [`Step`] the loop runs afterward.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use base::Universe;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, poll, read};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::TuiError;
use crate::screens::trading::{Mode, Panel, Pending, TradingState};
use crate::step::Step;
use crate::terminal::Tty;
use crate::venue::{AccountSnapshot, RestingOrder, Venue};
use crate::widgets::order_form::{FormSubmitResult, OrderFormState};

/// The cockpit application: the venue seam, cached reads, and the trading screen. Run it against a
/// [`Venue`] with `App::new(venue).run().await`.
pub struct App {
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
    pub fn new(venue: Arc<dyn Venue>) -> Self {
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

    /// Run the cockpit until the operator quits: set up the terminal (and panic hook), run the
    /// loop, and always restore the terminal.
    pub async fn run(&mut self) -> Result<(), TuiError> {
        Tty::install_panic_hook();
        let mut tty = Tty::enter()?;
        self.refresh().await;
        let result = self.main_loop(&mut tty).await;
        tty.restore()?;
        result
    }

    async fn main_loop(&mut self, tty: &mut Tty) -> Result<(), TuiError> {
        while self.running() {
            tty.draw(|frame| self.render(frame))?;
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
            *self.running_mut() = false;
            return Step::None;
        }
        if self.trading().mode() == Mode::Confirm {
            match key.code {
                KeyCode::Enter => return Step::Execute,
                KeyCode::Esc => self.trading_mut().cancel_confirm(),
                _ => {}
            }
            return Step::None;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                *self.running_mut() = false;
                Step::None
            }
            KeyCode::Char('r') => Step::Refresh,
            KeyCode::Tab => {
                self.trading_mut().next_panel();
                Step::None
            }
            KeyCode::BackTab => {
                self.trading_mut().previous_panel();
                Step::None
            }
            _ => self.handle_panel_key(key),
        }
    }

    fn handle_panel_key(&mut self, key: KeyEvent) -> Step {
        match self.trading().panel() {
            Panel::Order => self.handle_order_key(key),
            Panel::Positions => {
                let n = self.snapshot().positions().len();
                match key.code {
                    KeyCode::Up => self.trading_mut().positions_prev(),
                    KeyCode::Down => self.trading_mut().positions_next(n),
                    _ => {}
                }
                Step::None
            }
            Panel::Resting => {
                let n = self.resting().len();
                match key.code {
                    KeyCode::Up => self.trading_mut().resting_prev(),
                    KeyCode::Down => self.trading_mut().resting_next(n),
                    KeyCode::Char('c') | KeyCode::Enter => {
                        let Self { trading, resting, .. } = self;
                        trading.stage_cancel(resting);
                    }
                    _ => {}
                }
                Step::None
            }
        }
    }

    fn handle_order_key(&mut self, key: KeyEvent) -> Step {
        let form = self.trading().order_form();
        match key.code {
            KeyCode::Up => self.form_mut().previous_field(),
            KeyCode::Enter if form.is_on_last_field() => {
                // Validate + stage; the confirm dialog is the actual fire trigger.
                let Self { trading, universe, .. } = self;
                trading.stage_submit(universe);
            }
            KeyCode::Down | KeyCode::Enter => self.form_mut().next_field(),
            KeyCode::Backspace if Self::has_modifier(&key) => self.form_mut().clear_field(),
            KeyCode::Backspace => self.form_mut().backspace(),
            KeyCode::Delete => self.form_mut().delete(),
            KeyCode::Left => self.form_mut().move_left(),
            KeyCode::Right => self.form_mut().move_right(),
            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER) => {
                self.form_mut().input_char(c);
            }
            _ => {}
        }
        Step::None
    }

    fn form_mut(&mut self) -> &mut OrderFormState {
        self.trading.order_form_mut()
    }

    /// Execute the staged submit/cancel, record the outcome, and re-pull reads.
    async fn execute(&mut self) {
        match self.trading_mut().take_pending() {
            Some(Pending::Submit(order)) => {
                let result = match self.venue().submit(&order).await {
                    Ok(ack) => FormSubmitResult::Ack(ack),
                    Err(e) => FormSubmitResult::Error(e.to_string()),
                };
                self.trading_mut().set_submit_result(result);
            }
            Some(Pending::Cancel { coin, oid }) => {
                *self.status_mut() = Some(match self.venue().cancel(&coin, oid).await {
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
        match self.venue().mids().await {
            Ok(m) => *self.mids_mut() = m,
            Err(e) => *self.status_mut() = Some(format!("mids: {e}")),
        }
        match self.venue().snapshot().await {
            Ok(s) => *self.snapshot_mut() = s,
            Err(e) => *self.status_mut() = Some(format!("snapshot: {e}")),
        }
        match self.venue().resting().await {
            Ok(r) => *self.resting_mut() = r,
            Err(e) => *self.status_mut() = Some(format!("resting: {e}")),
        }
    }

    fn render(&self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(0), Constraint::Length(1)])
            .split(frame.area());
        self.render_header(frame, chunks[0]);
        self.trading()
            .render(frame, chunks[1], self.snapshot(), self.mids(), self.resting());
        self.render_footer(frame, chunks[2]);
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let ratio = self.snapshot().margin_ratio();
        let ratio_color = if ratio >= 0.8 {
            Color::Red
        } else if ratio >= 0.5 {
            Color::Yellow
        } else {
            Color::Green
        };
        let line = Line::from(vec![
            Span::raw(format!("value ${:>12.2}", self.snapshot().account_value())),
            Span::raw("   margin ratio "),
            Span::styled(
                format!("{:.1}%", ratio * 100.0),
                Style::default().fg(ratio_color).add_modifier(Modifier::BOLD),
            ),
        ]);
        frame
            .render_widget(Paragraph::new(line).block(Block::default().borders(Borders::ALL).title(" account ")), area);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let hint = match self.trading().mode() {
            Mode::Confirm => "Enter confirm   Esc cancel",
            Mode::Edit => "Tab panel   ↑↓ move   Enter submit/next   c cancel order   r refresh   q quit",
        };
        let text = match self.status() {
            Some(s) => format!("{s}    {hint}"),
            None => hint.to_string(),
        };
        frame.render_widget(Paragraph::new(text).style(Style::default().fg(Color::DarkGray)), area);
    }

    fn has_modifier(key: &KeyEvent) -> bool {
        key.modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT)
    }

    const fn mids(&self) -> &HashMap<String, f64> {
        &self.mids
    }

    fn mids_mut(&mut self) -> &mut HashMap<String, f64> {
        &mut self.mids
    }

    const fn resting(&self) -> &[RestingOrder] {
        self.resting.as_slice()
    }

    fn resting_mut(&mut self) -> &mut Vec<RestingOrder> {
        &mut self.resting
    }

    const fn running(&self) -> bool {
        self.running
    }

    fn running_mut(&mut self) -> &mut bool {
        &mut self.running
    }

    const fn snapshot(&self) -> &AccountSnapshot {
        &self.snapshot
    }

    fn snapshot_mut(&mut self) -> &mut AccountSnapshot {
        &mut self.snapshot
    }

    const fn status(&self) -> Option<&String> {
        self.status.as_ref()
    }

    fn status_mut(&mut self) -> &mut Option<String> {
        &mut self.status
    }

    const fn trading(&self) -> &TradingState {
        &self.trading
    }

    fn trading_mut(&mut self) -> &mut TradingState {
        &mut self.trading
    }

    fn venue(&self) -> &Arc<dyn Venue> {
        &self.venue
    }
}
