mod action;
mod app;
mod cli;
mod input;
mod log;
mod rabbit;
mod theme;
mod ui;
mod views;

use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{Event, EventStream, KeyEventKind};
use futures::StreamExt;
use tokio::sync::mpsc;
use tokio::time::{Duration, interval};

use crate::action::Action;
use crate::app::App;
use crate::cli::Cli;
use crate::rabbit::broker::Broker;
use crate::rabbit::mgmt::MgmtClient;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    install_panic_hook();

    let mgmt = MgmtClient::new(&cli.mgmt_url, &cli.vhost, &cli.username, &cli.password);
    let (action_tx, mut action_rx) = mpsc::channel::<Action>(64);
    let mut app = App::new(mgmt, action_tx);

    match Broker::connect(&cli.amqp_url).await {
        Ok(broker) => app.attach_broker(Arc::new(broker)),
        Err(error) => log::line(&format!("broker connect failed: {error}")),
    }

    // Kick off the first connection probe so the status bar fills immediately.
    app.request_refresh();

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app, &mut action_rx).await;
    ratatui::restore();
    result
}

/// The event loop (PLAN.md §4.2). Draws, then selects over key events, actions
/// arriving from background tasks, and a 5-second auto-refresh tick.
async fn run(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    action_rx: &mut mpsc::Receiver<Action>,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut ticker = interval(Duration::from_secs(5));

    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        tokio::select! {
            Some(Ok(event)) = events.next() => {
                if let Event::Key(key) = event {
                    // Windows sends press AND release — ignore release (G3).
                    if key.kind == KeyEventKind::Press {
                        app.handle_key(key);
                    }
                }
            }
            Some(action) = action_rx.recv() => {
                app.handle_action(action);
            }
            _ = ticker.tick() => {
                app.request_refresh();
            }
        }

        if app.should_quit() {
            break;
        }
    }
    Ok(())
}

/// Restore the terminal even on panic, so a crash never leaves the shell without
/// echo or a cursor (PLAN.md §4.5). Run `reset` if a dev crash slips through.
fn install_panic_hook() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        ratatui::restore();
        original(info);
    }));
}
