use lapin::{
    BasicProperties, Connection, ConnectionProperties,
    options::{BasicAckOptions, BasicGetOptions, BasicPublishOptions, QueueDeclareOptions},
    types::FieldTable,
};

use crate::rabbit::RabbitError;
use crate::rabbit::types::{Message, PublishSpec, QueueSpec};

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
            exclusive: !spec.durable,
            ..Default::default()
        };
        channel
            .queue_declare(spec.name.as_str().into(), options, FieldTable::default())
            .await?;
        Ok(())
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
            body: delivery.data.clone(),
        };
        delivery.acker.ack(BasicAckOptions::default()).await?;
        Ok(Some(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rabbit::types::{PublishSpec, QueueSpec};

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn declare_publish_get_roundtrip() {
        let url = "amqp://guest:guest@localhost:5672/%2f";
        let broker = Broker::connect(url).await.expect("connect failed");

        let queue = format!("rmqtui-test-{}", std::process::id());
        broker
            .declare_queue(&QueueSpec {
                name: queue.clone(),
                durable: false,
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
    }
}
