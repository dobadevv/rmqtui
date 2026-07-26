use std::borrow::Cow;
use std::time::Instant;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct Queue {
    pub name: String,
    pub vhost: String,
    pub durable: bool,
    pub messages_ready: u64,
    pub messages_unacknowledged: u64,
    pub consumers: u64,
    pub state: String,
    pub arguments: serde_json::Value, // TTL, x-dead-letter-*, x-max-length, ...
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct Exchange {
    pub name: String, // "" is the default exchange, rendered as "(default)".
    pub vhost: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub durable: bool,
    pub auto_delete: bool,
    pub internal: bool,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct Binding {
    pub source: String,
    pub destination: String,
    pub destination_type: String,
    pub routing_key: String,
    pub arguments: serde_json::Value,
}

/// The broker-global overview from `GET /api/overview`. Only the version is
/// needed for the status bar; serde ignores every other field.
#[derive(Debug, Clone, Deserialize)]
pub struct Overview {
    pub rabbitmq_version: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Message {
    pub routing_key: String,
    pub exchange: String,
    pub redelivered: bool,
    pub content_type: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub received_at: Instant,
}

impl Message {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn body_utf8_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    pub fn exchange_label(&self) -> &str {
        if self.exchange.is_empty() {
            "(default)"
        } else {
            &self.exchange
        }
    }

    pub fn content_type_label(&self) -> &str {
        self.content_type.as_deref().unwrap_or("(none)")
    }
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct QueueSpec {
    pub name: String,
    pub durable: bool,
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct PublishSpec {
    pub exchange: String,
    pub routing_key: String,
    pub body: Vec<u8>,
    pub content_type: Option<String>,
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct ExchangeSpec {
    pub name: String,
    pub kind: String,
    pub durable: bool,
}

#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct BindingSpec {
    pub source: String,
    pub destination: String,
    pub routing_key: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_deserializes_from_management_json() {
        let json = r#"{
            "name": "orders",
            "vhost": "/",
            "durable": true,
            "messages_ready": 3,
            "messages_unacknowledged": 1,
            "consumers": 2,
            "state": "running",
            "arguments": { "x-message-ttl": 60000 }
        }"#;
        let queue: Queue = serde_json::from_str(json).unwrap();
        assert_eq!(queue.name, "orders");
        assert_eq!(queue.vhost, "/");
        assert!(queue.durable);
        assert_eq!(queue.messages_ready, 3);
        assert_eq!(queue.messages_unacknowledged, 1);
        assert_eq!(queue.consumers, 2);
        assert_eq!(queue.state, "running");
        assert_eq!(queue.arguments["x-message-ttl"], 60000);
    }

    #[test]
    fn exchange_deserializes_and_renames_type_to_kind() {
        let json = r#"{
            "name": "events",
            "vhost": "/",
            "type": "topic",
            "durable": true,
            "auto_delete": false,
            "internal": false,
            "arguments": {}
        }"#;
        let exchange: Exchange = serde_json::from_str(json).unwrap();
        assert_eq!(exchange.name, "events");
        assert_eq!(exchange.kind, "topic");
        assert!(exchange.durable);
        assert!(!exchange.auto_delete);
        assert!(!exchange.internal);
    }

    #[test]
    fn binding_deserializes_from_management_json() {
        let json = r#"{
            "source": "events",
            "vhost": "/",
            "destination": "orders",
            "destination_type": "queue",
            "routing_key": "order.*",
            "arguments": {}
        }"#;
        let binding: Binding = serde_json::from_str(json).unwrap();
        assert_eq!(binding.source, "events");
        assert_eq!(binding.destination, "orders");
        assert_eq!(binding.destination_type, "queue");
        assert_eq!(binding.routing_key, "order.*");
    }

    #[test]
    fn overview_deserializes_and_ignores_extra_fields() {
        let json = r#"{
            "management_version": "4.0.0",
            "rabbitmq_version": "4.0.5",
            "erlang_version": "27.1"
        }"#;
        let overview: Overview = serde_json::from_str(json).unwrap();
        assert_eq!(overview.rabbitmq_version, "4.0.5");
    }

    #[test]
    fn message_body_renders_lossily() {
        let message = Message {
            routing_key: "k".into(),
            exchange: "ex".into(),
            redelivered: false,
            content_type: Some("text/plain".into()),
            headers: Vec::new(),
            body: b"hello".to_vec(),
            received_at: std::time::Instant::now(),
        };
        assert_eq!(message.body_utf8_lossy(), "hello");
    }

    #[test]
    fn message_body_renders_invalid_utf8_lossily() {
        let message = Message {
            routing_key: "k".into(),
            exchange: "ex".into(),
            redelivered: true,
            content_type: None,
            headers: vec![("x-trace".into(), "abc".into())],
            body: vec![0xf0, 0x28, 0x8c, 0x28],
            received_at: std::time::Instant::now(),
        };

        assert!(
            message
                .body_utf8_lossy()
                .contains(char::REPLACEMENT_CHARACTER)
        );
    }

    #[test]
    fn message_summary_identifies_default_exchange() {
        let message = Message {
            routing_key: "orders.created".into(),
            exchange: String::new(),
            redelivered: false,
            content_type: Some("application/json".into()),
            headers: Vec::new(),
            body: br#"{"ok":true}"#.to_vec(),
            received_at: std::time::Instant::now(),
        };

        assert_eq!(message.exchange_label(), "(default)");
        assert_eq!(message.content_type_label(), "application/json");
    }
}
