mod action;
mod app;
mod cli;
mod log;
mod rabbit;
mod ui;
mod views;

use anyhow::Result;
use clap::Parser;

use crate::cli::{Cli, Command};
use crate::rabbit::broker::Broker;
use crate::rabbit::mgmt::MgmtClient;
use crate::rabbit::types::{PublishSpec, QueueSpec};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::ListQueues => list_queues(&cli).await,
        Command::TestPublish => test_publish(&cli).await,
    }
}

async fn list_queues(cli: &Cli) -> Result<()> {
    let client = MgmtClient::new(&cli.mgmt_url, &cli.vhost, &cli.username, &cli.password);
    let queues = client.list_queues().await?;
    if queues.is_empty() {
        println!("(no queues)");
    } else {
        for queue in &queues {
            println!(
                "{:<30} ready={:<6} unacked={:<6} consumers={:<3} {}",
                queue.name,
                queue.messages_ready,
                queue.messages_unacknowledged,
                queue.consumers,
                queue.state,
            );
        }
    }
    Ok(())
}

async fn test_publish(cli: &Cli) -> Result<()> {
    let broker = Broker::connect(&cli.amqp_url).await?;
    let queue = format!("rmqtui-test-{}", std::process::id());

    broker
        .declare_queue(&QueueSpec {
            name: queue.clone(),
            durable: false,
        })
        .await?;
    println!("declared queue {queue}");

    let payload = b"hello from rmqtui phase A".to_vec();
    broker
        .publish(&PublishSpec {
            exchange: String::new(),
            routing_key: queue.clone(),
            body: payload,
            content_type: Some("text/plain".into()),
        })
        .await?;
    println!("published 1 message to {queue}");

    match broker.get_one(&queue).await? {
        Some(message) => println!("read back: {}", message.body_utf8_lossy()),
        None => println!("read back: (queue empty - unexpected)"),
    }
    Ok(())
}
