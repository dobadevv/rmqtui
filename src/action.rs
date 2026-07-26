use crate::rabbit::types::Queue;
use crate::views::View;

/// Every event in the app — key-derived and network-derived alike — becomes an
/// `Action` handled by `App::handle_action` (spec §8.1 / D2). Variants are added
/// as their phase lands; Phase B uses lifecycle, `QueuesLoaded`, connection, and
/// outcome variants.
#[derive(Debug)]
pub enum Action {
    // lifecycle / navigation
    Quit,
    Refresh,
    SwitchView(View),
    // data arriving from the network
    QueuesLoaded(Vec<Queue>),
    // connection state (drives the status bar)
    Connected { version: String },
    Disconnected(String),
    // user-visible outcomes
    Success(String),
    Error(String),
    // Phase C+ add: ExchangesLoaded, BindingsLoaded, MessagesPeeked, Delivery, Back
}
