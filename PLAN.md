# rmqtui — RabbitMQ Terminal UI (Rust + Ratatui)

A terminal client for RabbitMQ: browse queues and exchanges, create them, publish
messages, and tail a queue in real time.

**This plan is written for someone new to Rust.** It deliberately uses a small
set of well-known crates and avoids clever abstractions. Simple and working beats
elegant and stuck.

---

## 0. Read this before writing code

### 0.1 Verify the APIs — don't recall them

Two crates here had breaking releases recently, so most tutorials and most model
training data are out of date:

- **lapin 3.x** is runtime-agnostic and **defaults to tokio**. The crates
  `tokio-amqp`, `tokio-executor-trait`, `tokio-reactor-trait` and the
  `.with_executor(...)` / `.with_reactor(...)` builder calls appear in nearly
  every tutorial and are **obsolete**. Do not add them. lapin 3 also has built-in
  reconnection via `ConnectionProperties::enable_auto_recover()`. Many methods now
  take `impl Into<ShortString>`, so string literals need `.into()`.
- **ratatui 0.30+** is now a workspace. This app depends on the top-level
  `ratatui` crate, **not** `ratatui-core` (that one is for widget authors).

Rule: when something doesn't compile, run `cargo doc --open -p <crate>` and read
the real API. Never downgrade a crate to make an old snippet compile.

### 0.2 The one architectural fact that matters

RabbitMQ has two separate interfaces, and this app needs **both**. AMQP has no
"list queues" operation — that only exists in the HTTP Management API.

| What | Interface | Port | Crate |
|---|---|---|---|
| List queues / exchanges / bindings, see depths and rates | HTTP Management API | 15672 | `reqwest` |
| Create queue / exchange / binding, publish, get, consume, purge | AMQP | 5672 | `lapin` |

If the management plugin isn't enabled (`rabbitmq-plugins enable rabbitmq_management`),
say so clearly in the UI instead of failing silently.

---

## 1. Dependencies — all ten of them

```toml
[dependencies]
ratatui    = "0.30"
crossterm  = { version = "0.29", features = ["event-stream"] }
tokio      = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }
futures    = "0.3"
lapin      = "3"
reqwest    = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
serde      = { version = "1", features = ["derive"] }
serde_json = "1"
clap       = { version = "4", features = ["derive", "env"] }
anyhow     = "1"
```

Add them with `cargo add` so you get current versions. What each one is for:

- **ratatui** — draws the UI. **crossterm** — reads keys, controls the terminal.
- **tokio** — the async runtime; everything with `.await` runs on it.
- **futures** — provides `StreamExt`, which gives you `.next()` on lapin's consumer.
- **lapin** — AMQP client. **reqwest** — HTTP client for the management API.
- **serde** / **serde_json** — turn the management API's JSON into Rust structs.
- **clap** — command-line flags. **anyhow** — easy error handling (`Result<T>` and `?`).

**Do not add more crates without a concrete reason.** In particular you do not
need a text-input crate, a logging framework, a fuzzy matcher, or a snapshot
testing library. Each is replaced below by a few lines of ordinary code.

---

## 2. Rust concepts you will hit (and the standard answer)

Expect these. They are normal, not signs you're doing it wrong.

| You'll see | What it means | Do this |
|---|---|---|
| "cannot borrow as mutable more than once" | Two `&mut` to the same thing | Split the struct, or copy the small value out first |
| "`self` escapes the method body" in an async fn | Spawning a task that borrows `self` | `let tx = self.tx.clone();` before `tokio::spawn`, move the clone in |
| "future is not `Send`" | Holding a non-`Send` type across `.await` | Don't hold `std::sync::Mutex` guards or `Rc` across `.await` |
| "`Config` doesn't live long enough" in a spawned task | Task needs `'static` | Clone the data into the task, or wrap in `Arc` |
| "no method named `next`" on a Consumer | Missing trait import | `use futures::StreamExt;` |

Two habits that prevent most of this:

1. **Clone before you spawn.** `mpsc::Sender` and lapin's `Channel` are cheap to
   clone. Clone them into each task rather than sharing references.
2. **Pass messages, don't share state.** No `Arc<Mutex<App>>`. The UI owns its
   state; background tasks send it messages.

---

## 3. Project layout

Flat and boring on purpose. Fourteen files.

```
rmqtui/
├── Cargo.toml
├── PLAN.md
└── src/
    ├── main.rs        # parse flags, set up terminal, run the loop
    ├── cli.rs         # clap struct
    ├── log.rs         # ~10 lines: append a line to a file
    ├── action.rs      # the Action enum
    ├── app.rs         # App struct + the main loop + key handling
    ├── ui.rs          # all drawing code (split later if it gets long)
    ├── input.rs       # your own simple text input widget
    ├── rabbit/
    │   ├── mod.rs
    │   ├── types.rs   # Queue, Exchange, Binding, Message structs
    │   ├── mgmt.rs    # reqwest calls to the management API
    │   └── broker.rs  # lapin: connect, declare, publish, get, consume
    └── views/
        ├── mod.rs     # the View enum
        └── forms.rs   # create-queue / create-exchange / publish forms
```

**One rule:** `src/rabbit/` must never `use ratatui` or `use crossterm`. Keeping
RabbitMQ code separate from drawing code means you can test it with a plain
`#[tokio::test]` and no terminal involved.

---

## 4. How the app works

### 4.1 Everything is an `Action`

One enum describes every event in the app. Key presses become actions, and so do
results arriving from the network.

```rust
pub enum Action {
    Quit,
    Refresh,
    SwitchView(View),
    QueuesLoaded(Vec<Queue>),
    ExchangesLoaded(Vec<Exchange>),
    BindingsLoaded(Vec<Binding>),
    Delivery(Message),
    Success(String),
    Error(String),
}
```

### 4.2 The main loop

Ratatui does **not** give you an event loop — you write it. This is the whole
thing, and it is the most important code in the project:

```rust
loop {
    terminal.draw(|frame| ui::draw(frame, &mut app))?;

    tokio::select! {
        Some(Ok(event)) = events.next() => {
            if let crossterm::event::Event::Key(key) = event {
                // Windows sends press AND release — ignore release or every key fires twice
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key);
                }
            }
        }
        Some(action) = action_rx.recv() => {
            app.handle_action(action);
        }
        _ = ticker.tick() => {
            app.request_refresh();
        }
    }

    if app.should_quit { break; }
}
```

- `events` is `crossterm::event::EventStream` (needs the `event-stream` feature).
  Never use the blocking `event::read()` — it freezes everything.
- **Never `.await` a network call inside `handle_key` or `draw`.** Instead,
  `tokio::spawn` a task that does the work and sends back an `Action`.

### 4.3 Doing network work without freezing the UI

The pattern you'll use everywhere:

```rust
fn request_queues(&self) {
    let client = self.mgmt.clone();          // clone first
    let tx = self.action_tx.clone();         // clone first
    tokio::spawn(async move {                // then move into the task
        let action = match client.list_queues().await {
            Ok(queues) => Action::QueuesLoaded(queues),
            Err(e) => Action::Error(e.to_string()),
        };
        let _ = tx.send(action);
    });
}
```

The UI keeps drawing while that runs. When the result arrives, `select!` picks it
up and `handle_action` updates the state.

### 4.4 Real-time consuming

This is the part that looks hard and isn't, because lapin's `Consumer` is a
`Stream`. One task reads it and forwards each message as an `Action`:

```rust
tokio::spawn(async move {
    let mut consumer = channel.basic_consume(/* … */).await?;
    while let Some(delivery) = consumer.next().await {
        let delivery = delivery?;
        let _ = tx.send(Action::Delivery(Message::from(&delivery)));
        delivery.ack(BasicAckOptions::default()).await?;
    }
});
```

Keep messages in a `VecDeque` capped at ~500 — `push_back`, and `pop_front` when
it's full — so a busy queue can't exhaust memory.

To stop the consumer, use a `tokio::sync::watch` channel or an
`AtomicBool` the task checks each iteration. Do not just drop the handle.

### 4.5 Two things that will wreck your terminal

1. **`println!` while the TUI is running corrupts the screen.** That's why
   `log.rs` exists — a function that appends to `rmqtui.log`. Debug with
   `tail -f rmqtui.log` in a second terminal window. This will be your main
   debugging tool; set it up in Phase 0, not later.

2. **A panic leaves the terminal broken** (no echo, no cursor). Install a hook
   before entering raw mode so it always restores:

   ```rust
   let original = std::panic::take_hook();
   std::panic::set_hook(Box::new(move |info| {
       let _ = crossterm::terminal::disable_raw_mode();
       let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen);
       original(info);
   }));
   ```

   If you do wreck your terminal during development, `reset` in the shell fixes it.

---

## 5. Phases

One phase per session. Each ends with code that compiles, runs, and is committed.
Do not start phase N+1 until N works against a real broker.

Run this first and leave it running:

```yaml
# docker-compose.yml
services:
  rabbitmq:
    image: rabbitmq:4-management
    ports: ["5672:5672", "15672:15672"]
```

### Phase A — No TUI at all
**Do this phase first.** Learning async Rust, lapin, and Ratatui simultaneously
is where beginners get stuck. Build a plain command-line tool with `println!` —
no terminal UI — that can:

- connect to the management API and print a list of queue names
- connect over AMQP, declare a queue, publish a message, and read it back

That's it. When this works, you understand the RabbitMQ half of the project and
every later phase only adds drawing on top.

**Accept:** `cargo run -- list-queues` prints your queues; `cargo run -- test-publish`
publishes and reads back a message.

### Phase B — Terminal skeleton
- `main.rs`: clap flags (`--url`, `--mgmt-url`, `--vhost`), read the password
  from the `RMQTUI_PASSWORD` env var.
- Terminal setup/restore, the panic hook, `log.rs`.
- The `select!` loop, the `Action` enum, and a status bar showing connection
  state and the RabbitMQ version.
- **Accept:** it starts, shows a status bar, `q` quits, and the terminal is left
  clean. Add a temporary `panic!()`, confirm the terminal still restores, remove it.

### Phase C — Browse queues
- `mgmt.rs::list_queues()` → a `Table` with name, messages ready, unacked,
  consumers, state.
- Navigate with `j`/`k` and arrow keys; `TableState` tracks the selection.
- `r` refreshes; auto-refresh every 5 seconds via the ticker.
- **Accept:** the table populates and stays responsive while refreshing.

### Phase D — Exchanges and bindings
- Two more tables. `1`/`2`/`3` and `Tab` switch between them.
- `/` filters the current table — a simple `name.to_lowercase().contains(&query)`
  is completely fine. This is where you write `input.rs`: a `String` plus a cursor
  position, handling `Char(c)`, `Backspace`, `Left`, `Right`. About 50 lines.
- **Accept:** all three views work and filtering works on each.

### Phase E — Detail view
- `Enter` opens a scrollable detail pane for the selected row: all properties,
  plus a queue's arguments (TTL, dead-letter exchange, max-length) and bindings.
- `Esc` goes back.
- **Accept:** renders correctly for a queue that has arguments and a binding.

### Phase F — Create and delete
Over AMQP, using `lapin`.

- Create queue (name, durable, and optionally a type or arguments).
- Create exchange (name, type, durable).
- Create binding (source, destination, routing key).
- Delete queue/exchange, purge queue — each behind a confirmation prompt where
  the user types the name. No one-key deletes.
- Forms are a `Vec<Input>` with a focused index; `Tab` moves, `Enter` submits,
  `Esc` cancels.
- **Accept:** create a topic exchange and a queue, bind them, see them in the
  browse view, then purge and delete both.

### Phase G — Publish
- Form: exchange, routing key, body, and content-type. Add headers later if you
  want them — they're not needed to be useful.
- Use publisher confirms. Note lapin's **double await**: `basic_publish(...).await?`
  returns a `PublisherConfirm`, which you `.await?` again to get the confirmation.
  This trips up everyone once.
- Show success or failure in a message line at the bottom.
- **Accept:** publish to a bound exchange and watch the queue depth increase in
  the queues view.

### Phase H — Peek and tail
Two modes, and the difference must be obvious on screen, because one destroys data.

- **Peek** (`basic_get` with requeue) — fetches a few messages and puts them back.
  Label it honestly: requeued messages get marked `redelivered`.
- **Tail** (`basic_consume` with ack) — real-time, and **consumes the messages
  permanently**. Require a confirmation before starting.
- Call `basic_qos` with a prefetch of 50 so you don't pull a whole queue at once.
- Split screen: message list on the left, selected message body on the right.
- `space` pauses rendering, `c` clears, `Esc` stops the consumer.
- **Accept:** tail a queue while publishing from another terminal and watch
  messages arrive live; `Esc` stops it cleanly.

### Phase I — Polish
- Error messages in a bottom bar; remove every `unwrap()` from UI code paths.
- `?` help screen listing the keys.
- Enable `ConnectionProperties::enable_auto_recover()` and show connection state
  in the status bar.
- Optional, only if you want it: a TOML config file for saved connection profiles
  (this is when you'd add the `toml` and `directories` crates).
- `README.md` and `cargo clippy -- -D warnings` clean.

---

## 6. Keybindings

| Key | Action |
|---|---|
| `1` `2` `3` / `Tab` | Queues / Exchanges / Bindings |
| `j` `k` / arrows | Move |
| `Enter` | Detail |
| `Esc` | Back / cancel |
| `/` | Filter |
| `r` | Refresh |
| `n` | New queue or exchange |
| `b` | New binding |
| `P` | Publish |
| `t` | Tail queue |
| `m` | Peek messages |
| `p` | Purge (confirm) |
| `d` | Delete (confirm) |
| `?` | Help |
| `q` | Quit |

---

## 7. Testing

Keep it proportionate. No snapshot testing, no container orchestration.

- Plain `#[tokio::test]` tests in `src/rabbit/` that run against the
  `docker compose` broker on localhost. Cover: declare → bind → publish → get →
  purge → delete.
- Mark them `#[ignore]` so `cargo test` stays fast; run with
  `cargo test -- --ignored` when the broker is up.
- The UI is verified by using it. That's fine for a project this size.

---

## 8. Gotchas — do not rediscover these

1. **Vhost `/` must be written as `%2F`** in management API URLs and in the AMQP
   connection URL (`amqp://user:pass@localhost:5672/%2f`). This is the most
   common RabbitMQ bug there is.
2. `println!` while the TUI runs corrupts the display. Log to a file.
3. Filter on `KeyEventKind::Press` or Windows fires every key twice.
4. Don't share one lapin `Channel` between publishing and consuming. Call
   `create_channel()` again — it's cheap.
5. Declaring an existing queue with *different* arguments returns
   `PRECONDITION_FAILED (406)` and **closes the channel**. Catch it, make a new
   channel, show a readable error.
6. Management API numbers are sampled, so depths lag by a few seconds. Don't
   imply they're exact.
7. `basic_get` in a loop is slow — it is not a replacement for `basic_consume`.
8. Never hold a `std::sync::Mutex` guard across an `.await`.
9. Test the layout at 80 columns. `Constraint::Min` on several columns at once
   can silently truncate.

---

## 9. How to drive this with Claude Code

- Put this file at the repo root, with a `CLAUDE.md` pointing at it.
- Start each session: *"Read PLAN.md. Implement Phase X only. Stop when the
  acceptance criteria are met."*
- **Add this instruction to CLAUDE.md:** *"Do not add dependencies beyond the ten
  in PLAN.md §1 without asking first."* Models reach for a crate whenever
  something is slightly awkward, and dependency creep is exactly what this plan
  is guarding against.
- Keep `docker compose up` running so acceptance criteria get verified, not assumed.
- Ask for `src/rabbit/` before UI code in each phase — it compiles and tests
  without a terminal, so mistakes surface faster.
- When lapin or ratatui code won't compile, say: *"read the crate docs with
  `cargo doc`, don't guess the API."*
- **Ask it to explain, not just to write.** After each phase: *"walk me through
  what you wrote and why."* You're learning Rust here; code you don't understand
  becomes code you can't debug in Phase H.
- Commit at every phase boundary. If a phase goes badly, `git reset --hard` is
  faster than untangling it.
