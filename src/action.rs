use crate::rabbit::types::{Binding, Exchange, Queue};
use crate::views::View;

/// Every event in the app — key-derived and network-derived alike — becomes an
/// `Action` handled by `App::handle_action` (spec §8.1 / D2). Variants are added
/// as their phase lands; Phase B uses lifecycle, `QueuesLoaded`, connection, and
/// outcome variants.
#[derive(Debug)]
#[allow(dead_code)]
pub enum Action {
    // lifecycle / navigation
    Quit,
    Refresh,
    SwitchView(View),
    // data arriving from the network
    QueuesLoaded(Vec<Queue>),
    ExchangesLoaded(Vec<Exchange>),
    BindingsLoaded(Vec<Binding>),
    // connection state (drives the status bar)
    Connected { version: String },
    Disconnected(String),
    // user-visible outcomes
    Success(String),
    Error(String),
}
