use lapin::{
    BasicProperties, Connection, ConnectionProperties, ExchangeKind,
    options::{
        BasicAckOptions, BasicGetOptions, BasicPublishOptions, ExchangeDeclareOptions,
        ExchangeDeleteOptions, QueueBindOptions, QueueDeclareOptions, QueueDeleteOptions,
        QueuePurgeOptions,
    },
    types::FieldTable,
};

use crate::rabbit::RabbitError;
use crate::rabbit::types::{BindingSpec, ExchangeSpec, Message, PublishSpec, QueueSpec};

#[cfg_attr(not(test), allow(dead_code))]
pub struct Broker {
    connection: Connection,
}

#[cfg_attr(not(test), allow(dead_code))]
impl Broker {
    pub async fn connect(amqp_url: &str) -> Result<Self, RabbitError> {
        let connection = Connection::connect(amqp_url, ConnectionProperties::default()).await?;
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

    pub async fn get_one(&self, queue: &str) -> Result<Option<Message>, RabbitError> {
        let channel = self.connection.create_channel().await?;
        let Some(delivery) = channel
            .basic_get(
                queue.into(),
                BasicGetOptions { no_ack: false },
            )
            .await?
        else {
            return Ok(None);
        };
        let message = Message {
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
            received_at: std::time::Instant::now(),
        };
        delivery.acker.ack(BasicAckOptions::default()).await?;
        Ok(Some(message))
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::RabbitError;
    use crate::rabbit::types::{BindingSpec, ExchangeSpec, PublishSpec, QueueSpec};

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn declare_publish_get_roundtrip() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");

        let queue = format!("rmqtui-test-{}", std::process::id());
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
                body: b"phase-a payload".to_vec(),
                content_type: Some("text/plain".into()),
            })
            .await
            .expect("publish failed");

        let got = broker.get_one(&queue).await.expect("get failed");
        let message = got.expect("expected a message, got none");
        assert_eq!(message.body_utf8_lossy(), "phase-a payload");

        let empty = broker.get_one(&queue).await.expect("second get failed");
        assert!(
            empty.is_none(),
            "queue should be empty after the single message"
        );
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

        let got = broker.get_one(&queue).await.expect("get failed");
        assert!(got.is_some(), "expected the routed message");

        broker.purge_queue(&queue).await.expect("purge failed");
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
}
