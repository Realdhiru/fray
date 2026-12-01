//! Terminal lifecycle management, raw mode, alternate screen buffer,
//! mouse capture, panic hooks, and terminal geometry verification.

use std::io::{self, stdout, Stdout};
use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crossterm::{
    cursor,
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    terminal::{
        disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
    },
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
#[cfg(unix)]
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
#[cfg(unix)]
use signal_hook::iterator::Signals;

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

/// Guard that restores terminal state on drop or program crash/exit
pub struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    interrupted: Arc<AtomicBool>,
}

impl TerminalGuard {
    /// Initialize raw mode, alternate screen buffer, mouse capture, bracketed paste, and panic hook
    pub fn init() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableMouseCapture,
            cursor::Hide
        )?;

        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;

        // Set panic hook to restore terminal so terminal is never left broken
        let default_hook = panic::take_hook();
        panic::set_hook(Box::new(move |panic_info| {
            let _ = Self::restore_raw();
            default_hook(panic_info);
        }));

        // Set up Unix signal handler for SIGINT, SIGTERM, SIGHUP
        let interrupted = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        {
            let interrupted_clone = Arc::clone(&interrupted);
            if let Ok(mut signals) = Signals::new([SIGINT, SIGTERM, SIGHUP]) {
                std::thread::spawn(move || {
                    for _sig in signals.forever() {
                        interrupted_clone.store(true, Ordering::SeqCst);
                        let _ = Self::restore_raw();
                        std::process::exit(130);
                    }
                });
            }
        }

        Ok(Self {
            terminal,
            interrupted,
        })
    }

    /// Access mutable reference to Ratatui terminal
    pub fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        &mut self.terminal
    }

    /// Check if interrupt signal was caught
    pub fn is_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::SeqCst)
    }

    /// Restores terminal from raw mode, mouse capture, and alternate screen without needing self
    pub fn restore_raw() -> io::Result<()> {
        let mut stdout = stdout();
        let _ = execute!(
            stdout,
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen,
            cursor::Show
        );
        disable_raw_mode()?;
        Ok(())
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = Self::restore_raw();
    }
}
