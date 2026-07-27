# rmqtui

`rmqtui` is a terminal UI for RabbitMQ. It can browse queues, exchanges, and
bindings; inspect details; create, bind, purge, and delete AMQP entities; publish
messages; peek messages without consuming; and tail a queue in real time.

## Preview

Browse queues with live depth and state:

![Queue browser](assets/list_queues.png)

Inspect an entity's details, arguments, and bindings:

![Queue detail](assets/detail_queue.png)

Browse exchanges by type and durability:

![Exchange browser](assets/list_exchanges.png)

## Install

Pick whichever fits you. All three give you the same `rmqtui` binary.

### 1. Prebuilt binary (no toolchain required)

Downloads a ready-to-run binary for your platform and puts it on your `PATH`.

```bash
# macOS / Linux
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/dobadevv/rmqtui/releases/latest/download/rmqtui-installer.sh | sh
```

```powershell
# Windows (PowerShell)
powershell -c "irm https://github.com/dobadevv/rmqtui/releases/latest/download/rmqtui-installer.ps1 | iex"
```

Prefer to grab the archive yourself? Download it from the
[Releases page](https://github.com/dobadevv/rmqtui/releases) — builds are provided
for macOS (Apple Silicon & Intel), Linux (arm64 & x86_64), and Windows (x86_64).

### 2. From crates.io (requires a Rust toolchain)

```bash
cargo install rmqtui
```

### 3. From source

```bash
git clone https://github.com/dobadevv/rmqtui.git
cd rmqtui
cargo install --path .
```

## Connecting to your RabbitMQ

`rmqtui` talks to two endpoints on your broker:

- the **management HTTP API** (default port `15672`) for reading lists and overviews —
  your RabbitMQ must have the [management plugin](https://www.rabbitmq.com/management.html)
  enabled;
- **AMQP** (default port `5672`) for actions such as publish, peek, tail, and
  declare/bind/delete.

Point `rmqtui` at your broker with flags or environment variables:

```text
--mgmt-url    RMQTUI_MGMT_URL   default http://localhost:15672
--amqp-url    RMQTUI_AMQP_URL   default amqp://guest:guest@localhost:5672/%2f
--vhost       RMQTUI_VHOST      default /
--username    RMQTUI_USERNAME   default guest
--password    RMQTUI_PASSWORD   default guest
```

The management API authenticates with `--username` / `--password`; AMQP uses the
credentials embedded in `--amqp-url`. Connecting to a remote broker looks like:

```bash
rmqtui \
  --mgmt-url https://rabbit.example.com:15672 \
  --amqp-url amqp://me:secret@rabbit.example.com:5672/%2f \
  --username me \
  --password secret
```

Or via environment variables (handy for keeping the password out of shell history):

```bash
export RMQTUI_MGMT_URL=https://rabbit.example.com:15672
export RMQTUI_AMQP_URL=amqp://me:secret@rabbit.example.com:5672/%2f
export RMQTUI_USERNAME=me
export RMQTUI_PASSWORD=secret
rmqtui
```

The default RabbitMQ vhost `/` is encoded as `%2f` in the AMQP URL. To target a named
vhost, use its URL-encoded form in `--amqp-url` and set `--vhost` accordingly.

## Keys

```text
1 / 2 / 3   switch queues / exchanges / bindings
Tab         next browse view
j / k       move selection
r           refresh
/           filter current table
Enter       open detail
n           create queue, exchange, or binding from the active browse view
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

## Development

```bash
cargo fmt --all -- --check
cargo test
cargo clippy -- -D warnings
cargo test -- --ignored
```

The ignored tests hit a live broker on `localhost:15672` / `localhost:5672`. A local
one is provided via `docker compose up -d rabbitmq`.
