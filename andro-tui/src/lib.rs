// andro-tui/src/lib.rs
pub mod app;
pub mod ui;
pub mod widgets;

use ratatui::{
    backend::CrosstermBackend,
    Terminal,
};
use crossterm::{
    execute,
    terminal::{enable_raw_mode, disable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io;
use andro_core::{AndroConfig, Result, AndroError, device::{DeviceManager, LogLine, LogLevel}, project::Project, gradle::GradleBuild, sync::SyncManager};

pub async fn run_tui(config: AndroConfig, device_serial: Option<String>) -> Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Initialize app state
    let mut app = app::App::new(config, device_serial).await?;

    // Run event loop
    let res = app.run(&mut terminal).await;

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}