use crate::rabbit::types::{Binding, Exchange, Message, Queue};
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
    MessagesPeeked(Vec<Message>),
    Delivery(Message),
    // connection state (drives the status bar)
    Connected { version: String },
    Disconnected(String),
    // user-visible outcomes
    Success(String),
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> crate::rabbit::types::Message {
        crate::rabbit::types::Message {
            routing_key: "orders.created".into(),
            exchange: "events".into(),
            redelivered: false,
            content_type: None,
            headers: Vec::new(),
            body: b"payload".to_vec(),
            received_at: std::time::Instant::now(),
        }
    }

    #[test]
    fn message_actions_carry_messages() {
        match Action::MessagesPeeked(vec![message()]) {
            Action::MessagesPeeked(messages) => assert_eq!(messages.len(), 1),
            other => panic!("unexpected action: {other:?}"),
        }

        match Action::Delivery(message()) {
            Action::Delivery(delivery) => assert_eq!(delivery.routing_key, "orders.created"),
            other => panic!("unexpected action: {other:?}"),
        }
    }
}
