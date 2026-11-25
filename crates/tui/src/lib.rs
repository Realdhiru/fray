//! fray-tui: Terminal User Interface for fray AI music stem separation.

pub mod app;
pub mod screens;
pub mod terminal;
pub mod theme;
pub mod widgets;

pub use app::App;
pub use terminal::TerminalGuard;
pub use theme::Theme;

/// Launches the interactive TUI application.
pub fn run(initial_input: Option<String>) -> std::io::Result<()> {
    let mut guard = TerminalGuard::init()?;
    let mut app = App::new(initial_input);
    app.run(&mut guard)?;
    Ok(())
}
