use std::time::Instant;

use futures::StreamExt;
use lapin::{
    BasicProperties, Connection, ConnectionProperties, ExchangeKind,
    message::Delivery,
    options::{
        BasicAckOptions, BasicConsumeOptions, BasicGetOptions, BasicPublishOptions,
        BasicQosOptions, BasicRejectOptions, ExchangeDeclareOptions, ExchangeDeleteOptions,
        QueueBindOptions, QueueDeclareOptions, QueueDeleteOptions, QueuePurgeOptions,
    },
    types::FieldTable,
};
use tokio::sync::{mpsc, watch};

use crate::action::Action;
use crate::rabbit::RabbitError;
use crate::rabbit::types::{BindingSpec, ExchangeSpec, Message, PublishSpec, QueueSpec};

#[cfg_attr(not(test), allow(dead_code))]
pub struct Broker {
    connection: Connection,
}

#[cfg_attr(not(test), allow(dead_code))]
impl Broker {
    pub async fn connect(amqp_url: &str) -> Result<Self, RabbitError> {
        let connection = Connection::connect(amqp_url, connection_properties()).await?;
        Ok(Self { connection })
    }

    pub async fn declare_queue(&self, spec: &QueueSpec) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        let options = QueueDeclareOptions {
            durable: spec.durable,
            ..Default::default()
        };
        channel
            .queue_declare(spec.name.as_str().into(), options, FieldTable::default())
            .await?;
        Ok(())
    }

    pub async fn declare_exchange(&self, spec: &ExchangeSpec) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        let options = ExchangeDeclareOptions {
            durable: spec.durable,
            ..Default::default()
        };
        channel
            .exchange_declare(
                spec.name.as_str().into(),
                exchange_kind(&spec.kind),
                options,
                FieldTable::default(),
            )
            .await?;
        Ok(())
    }

    pub async fn bind(&self, spec: &BindingSpec) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        channel
            .queue_bind(
                spec.destination.as_str().into(),
                spec.source.as_str().into(),
                spec.routing_key.as_str().into(),
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await?;
        Ok(())
    }

    pub async fn delete_queue(&self, name: &str) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        channel
            .queue_delete(name.into(), QueueDeleteOptions::default())
            .await?;
        Ok(())
    }

    pub async fn delete_exchange(&self, name: &str) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        channel
            .exchange_delete(name.into(), ExchangeDeleteOptions::default())
            .await?;
        Ok(())
    }

    pub async fn purge_queue(&self, name: &str) -> Result<u32, RabbitError> {
        let channel = self.connection.create_channel().await?;
        let purged = channel
            .queue_purge(name.into(), QueuePurgeOptions::default())
            .await?;
        Ok(purged)
    }

    pub async fn publish(&self, spec: &PublishSpec) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        let mut properties = BasicProperties::default();
        if let Some(content_type) = &spec.content_type {
            properties = properties.with_content_type(content_type.as_str().into());
        }

        channel
            .basic_publish(
                spec.exchange.as_str().into(),
                spec.routing_key.as_str().into(),
                BasicPublishOptions::default(),
                &spec.body,
                properties,
            )
            .await?
            .await?;
        Ok(())
    }

    pub async fn peek(&self, queue: &str, count: usize) -> Result<Vec<Message>, RabbitError> {
        let channel = self.connection.create_channel().await?;
        let mut messages = Vec::new();
        let mut deliveries = Vec::new();

        for _ in 0..count {
            let Some(delivery) = channel
                .basic_get(queue.into(), BasicGetOptions { no_ack: false })
                .await?
            else {
                break;
            };

            let message = message_from_delivery(&delivery);
            messages.push(message);
            deliveries.push(delivery);
        }

        for delivery in deliveries {
            delivery
                .acker
                .reject(BasicRejectOptions { requeue: true })
                .await?;
        }

        Ok(messages)
    }

    pub async fn consume(
        &self,
        queue: &str,
        out: mpsc::Sender<Action>,
        mut stop: watch::Receiver<bool>,
    ) -> Result<(), RabbitError> {
        let channel = self.connection.create_channel().await?;
        channel.basic_qos(50, BasicQosOptions::default()).await?;
        let mut consumer = channel
            .basic_consume(
                queue.into(),
                "rmqtui-tail".into(),
                BasicConsumeOptions::default(),
                FieldTable::default(),
            )
            .await?;

        loop {
            tokio::select! {
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        break;
                    }
                }
                delivery = consumer.next() => {
                    let Some(delivery) = delivery else {
                        break;
                    };
                    let delivery = delivery?;
                    let message = message_from_delivery(&delivery);
                    delivery.acker.ack(BasicAckOptions::default()).await?;
                    if out.send(Action::Delivery(message)).await.is_err() {
                        break;
                    }
                }
            }
        }

        Ok(())
    }
}

fn connection_properties() -> ConnectionProperties {
    ConnectionProperties::default().enable_auto_recover()
}

fn exchange_kind(kind: &str) -> ExchangeKind {
    match kind {
        "fanout" => ExchangeKind::Fanout,
        "topic" => ExchangeKind::Topic,
        "headers" => ExchangeKind::Headers,
        "direct" => ExchangeKind::Direct,
        other => ExchangeKind::Custom(other.to_string()),
    }
}

fn message_from_delivery(delivery: &Delivery) -> Message {
    Message {
        routing_key: delivery.routing_key.as_str().to_string(),
        exchange: delivery.exchange.as_str().to_string(),
        redelivered: delivery.redelivered,
        content_type: delivery
            .properties
            .content_type()
            .as_ref()
            .map(|content_type| content_type.as_str().to_string()),
        headers: Vec::new(),
        body: delivery.data.clone(),
        received_at: Instant::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::RabbitError;
    use crate::rabbit::types::{BindingSpec, ExchangeSpec, PublishSpec, QueueSpec};

    #[test]
    fn connection_properties_enable_auto_recovery() {
        let properties = connection_properties();
        let rendered = format!("{properties:?}");
        assert!(
            rendered.contains("auto_recover: true"),
            "expected auto recovery in {rendered}"
        );
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn peek_requeues_messages() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");

        let queue = format!("rmqtui-peek-{}", std::process::id());
        broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: true,
            })
            .await
            .expect("declare failed");

        broker
            .publish(&PublishSpec {
                exchange: String::new(),
                routing_key: queue.clone(),
                body: b"peek payload".to_vec(),
                content_type: Some("text/plain".into()),
            })
            .await
            .expect("publish failed");

        let first = broker.peek(&queue, 5).await.expect("first peek failed");
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].body_utf8_lossy(), "peek payload");

        let second = broker.peek(&queue, 5).await.expect("second peek failed");
        assert_eq!(second.len(), 1, "peek must requeue the message");

        let purged = broker.purge_queue(&queue).await.expect("purge failed");
        assert_eq!(purged, 1);
        broker
            .delete_queue(&queue)
            .await
            .expect("cleanup delete failed");
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn declare_bind_publish_get_purge_delete_lifecycle() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");

        let suffix = std::process::id();
        let queue = format!("rmqtui-f-q-{suffix}");
        let exchange = format!("rmqtui-f-x-{suffix}");
        let routing_key = "rmqtui.key";

        broker
            .declare_exchange(&ExchangeSpec {
                name: exchange.clone(),
                kind: "topic".into(),
                durable: false,
            })
            .await
            .expect("declare_exchange failed");
        broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: true,
            })
            .await
            .expect("declare_queue failed");
        broker
            .bind(&BindingSpec {
                source: exchange.clone(),
                destination: queue.clone(),
                routing_key: routing_key.into(),
            })
            .await
            .expect("bind failed");

        broker
            .publish(&PublishSpec {
                exchange: exchange.clone(),
                routing_key: routing_key.into(),
                body: b"phase-f payload".to_vec(),
                content_type: None,
            })
            .await
            .expect("publish failed");

        let got = broker.peek(&queue, 1).await.expect("peek failed");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].body_utf8_lossy(), "phase-f payload");

        let purged = broker.purge_queue(&queue).await.expect("purge failed");
        assert_eq!(purged, 1);
        broker
            .delete_queue(&queue)
            .await
            .expect("delete_queue failed");
        broker
            .delete_exchange(&exchange)
            .await
            .expect("delete_exchange failed");
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn redeclaring_a_queue_with_different_durability_is_precondition_failed() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");
        let queue = format!("rmqtui-f-pre-{}", std::process::id());

        broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: true,
            })
            .await
            .expect("first declare failed");

        let result = broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: false,
            })
            .await;
        assert!(
            matches!(result, Err(RabbitError::PreconditionFailed(_))),
            "expected PreconditionFailed, got: {result:?}"
        );

        broker
            .delete_queue(&queue)
            .await
            .expect("cleanup delete failed");
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn consume_sends_delivery_and_acks_message() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");

        let queue = format!("rmqtui-tail-{}", std::process::id());
        broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: true,
            })
            .await
            .expect("declare failed");

        let (action_tx, mut action_rx) = tokio::sync::mpsc::channel(16);
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let consumer_broker = Broker::connect(url).await.expect("second connect failed");
        let consumer_queue = queue.clone();
        let consumer = tokio::spawn(async move {
            consumer_broker
                .consume(&consumer_queue, action_tx, stop_rx)
                .await
        });

        broker
            .publish(&PublishSpec {
                exchange: String::new(),
                routing_key: queue.clone(),
                body: b"tail payload".to_vec(),
                content_type: Some("text/plain".into()),
            })
            .await
            .expect("publish failed");

        let action = tokio::time::timeout(std::time::Duration::from_secs(5), action_rx.recv())
            .await
            .expect("timed out waiting for delivery")
            .expect("action channel closed");
        match action {
            Action::Delivery(message) => assert_eq!(message.body_utf8_lossy(), "tail payload"),
            other => panic!("unexpected action: {other:?}"),
        }

        stop_tx.send(true).expect("stop signal failed");
        consumer
            .await
            .expect("consumer panicked")
            .expect("consume failed");

        let remaining = broker.peek(&queue, 1).await.expect("peek failed");
        assert!(remaining.is_empty(), "tail must ack consumed messages");
        broker
            .delete_queue(&queue)
            .await
            .expect("cleanup delete failed");
    }
}
