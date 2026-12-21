//! Terminal lifecycle: raw mode + alternate screen + bracketed paste on entry, always restored on
//! exit — including on panic, via a hook installed before the loop runs.

use std::io::{Stdout, stdout};

use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use crossterm::{ExecutableCommand, execute};
use ratatui::backend::CrosstermBackend;
use ratatui::{Frame, Terminal};

/// The raw-mode alternate-screen terminal the app draws into.
pub(crate) struct Tty {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl Tty {
    /// Enter raw mode + alternate screen + bracketed paste.
    pub(crate) fn enter() -> std::io::Result<Self> {
        enable_raw_mode()?;
        let mut out = stdout();
        execute!(out, EnterAlternateScreen, EnableBracketedPaste)?;
        Ok(Self {
            terminal: Terminal::new(CrosstermBackend::new(out))?,
        })
    }

    /// Draw one frame.
    pub(crate) fn draw(&mut self, render: impl FnOnce(&mut Frame)) -> std::io::Result<()> {
        self.terminal_mut().draw(render).map(|_| ())
    }

    /// Restore the terminal to its pre-launch state. Safe to call more than once.
    pub(crate) fn restore(&mut self) -> std::io::Result<()> {
        disable_raw_mode()?;
        execute!(self.terminal_mut().backend_mut(), LeaveAlternateScreen, DisableBracketedPaste)?;
        self.terminal_mut().show_cursor()
    }

    /// Install a panic hook that restores the terminal before the default hook prints the panic, so
    /// a crash never leaves the user in a wedged raw-mode screen.
    pub(crate) fn install_panic_hook() {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = disable_raw_mode();
            let _ = stdout().execute(LeaveAlternateScreen);
            let _ = stdout().execute(DisableBracketedPaste);
            hook(info);
        }));
    }

    fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        &mut self.terminal
    }
}
