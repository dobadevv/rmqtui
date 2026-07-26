use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "rmqtui", version, about)]
pub struct Cli {
    #[arg(
        long,
        env = "RMQTUI_MGMT_URL",
        default_value = "http://localhost:15672"
    )]
    pub mgmt_url: String,

    #[arg(
        long,
        env = "RMQTUI_AMQP_URL",
        default_value = "amqp://guest:guest@localhost:5672/%2f"
    )]
    pub amqp_url: String,

    #[arg(long, env = "RMQTUI_VHOST", default_value = "/")]
    pub vhost: String,

    #[arg(long, env = "RMQTUI_USERNAME", default_value = "guest")]
    pub username: String,

    #[arg(long, env = "RMQTUI_PASSWORD", default_value = "guest")]
    pub password: String,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    ListQueues,
    TestPublish,
}
