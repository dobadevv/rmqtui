# rmqtui

`rmqtui` is a terminal UI for RabbitMQ. It can browse queues, exchanges, and
bindings; inspect details; create, bind, purge, and delete AMQP entities; publish
messages; peek messages without consuming; and tail a queue in real time.

## Requirements

- Rust 2024 toolchain
- RabbitMQ with the management plugin enabled
- Management API on `http://localhost:15672`
- AMQP on `amqp://guest:guest@localhost:5672/%2f`

Start the local broker:

```bash
docker compose up -d rabbitmq
```

Run the app with `cargo run`.

## Configuration

Flags and environment variables:

```text
--mgmt-url    RMQTUI_MGMT_URL   default http://localhost:15672
--amqp-url    RMQTUI_AMQP_URL   default amqp://guest:guest@localhost:5672/%2f
--vhost       RMQTUI_VHOST      default /
--username    RMQTUI_USERNAME   default guest
--password    RMQTUI_PASSWORD   default guest
```

The default RabbitMQ vhost `/` is encoded as `%2f` in the AMQP URL.

## Keys

```text
1 / 2 / 3   switch queues / exchanges / bindings
Tab         next browse view
j / k       move selection
r           refresh
/           filter current table
Enter       open detail
n           create queue or exchange from the active browse view
b           create binding
d           delete selected queue or exchange after typed confirmation
p           purge selected queue after typed confirmation
P           publish
m           peek selected queue without consuming
t           tail selected queue and consume messages after typed confirmation
Space       pause or resume tail rendering
c           clear message list
?           help
Esc         back, cancel, clear filter, or stop tail
q           quit
```

## Notes

- Tail consumes and acknowledges messages permanently.
- Peek uses `basic_get` with requeue enabled.
- RabbitMQ queue depths are sampled by the management API and can lag.
- Runtime diagnostics are appended to `rmqtui.log`; avoid `println!` while the TUI is active.

## Verify

```bash
cargo fmt --all -- --check
cargo test
cargo clippy -- -D warnings
cargo test -- --ignored
```

The ignored tests expect the local Docker RabbitMQ broker to be running.
