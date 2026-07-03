//! Terminal lifecycle: raw mode + alternate screen + bracketed paste on entry, always restored on
//! exit — including on panic, via a hook installed before the loop runs.

use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::{ExecutableCommand, execute};
use ratatui::Terminal as RatatuiTerminal;
use ratatui::backend::CrosstermBackend;
use std::io::{Stdout, stdout};

/// The concrete terminal the app draws into.
pub(crate) type Terminal = RatatuiTerminal<CrosstermBackend<Stdout>>;

/// Enter raw mode + alternate screen + bracketed paste, returning the ratatui terminal.
pub(crate) fn setup_terminal() -> std::io::Result<Terminal> {
    enable_raw_mode()?;
    let mut out = stdout();
    execute!(out, EnterAlternateScreen, EnableBracketedPaste)?;
    RatatuiTerminal::new(CrosstermBackend::new(out))
}

/// Restore the terminal to its pre-launch state. Safe to call more than once.
pub(crate) fn restore_terminal(terminal: &mut Terminal) -> std::io::Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()
}

/// Install a panic hook that restores the terminal before the default hook prints the panic, so a
/// crash never leaves the user in a wedged raw-mode screen.
pub(crate) fn setup_panic_handler() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = stdout().execute(LeaveAlternateScreen);
        let _ = stdout().execute(DisableBracketedPaste);
        hook(info);
    }));
}
