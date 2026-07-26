use std::borrow::Cow;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct Queue {
    pub name: String,
    pub vhost: String,
    pub messages_ready: u64,
    pub messages_unacknowledged: u64,
    pub consumers: u64,
    pub state: String,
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
    pub body: Vec<u8>,
}

impl Message {
    pub fn body_utf8_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }
}

#[derive(Debug, Clone)]
pub struct QueueSpec {
    pub name: String,
    pub durable: bool,
}

#[derive(Debug, Clone)]
pub struct PublishSpec {
    pub exchange: String,
    pub routing_key: String,
    pub body: Vec<u8>,
    pub content_type: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_deserializes_from_management_json() {
        let json = r#"{
            "name": "orders",
            "vhost": "/",
            "messages_ready": 3,
            "messages_unacknowledged": 1,
            "consumers": 2,
            "state": "running"
        }"#;
        let queue: Queue = serde_json::from_str(json).unwrap();
        assert_eq!(queue.name, "orders");
        assert_eq!(queue.vhost, "/");
        assert_eq!(queue.messages_ready, 3);
        assert_eq!(queue.messages_unacknowledged, 1);
        assert_eq!(queue.consumers, 2);
        assert_eq!(queue.state, "running");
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
            body: b"hello".to_vec(),
        };
        assert_eq!(message.body_utf8_lossy(), "hello");
    }
}
