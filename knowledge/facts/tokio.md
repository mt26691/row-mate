# tokio 1.55.1

- A task that was woken last sits in the LIFO slot of its worker, and no other worker can take it from there. So code that wakes a task and then blocks its thread leaves the task stranded until it returns. Our `RowSink` avoids it, see `runtime/src/run.rs`. (source, `worker.rs`)
- With the clock paused, `Instant::now()` stands still until every task waits. Tests that need a real server must not pause it. (tested)

# Panics in Rust 1.100.1

- `panic::take_hook` panics on a thread that is already panicking, which ends the process. `runtime/src/guard.rs` asks first. (source, not provoked in a test)
- A panic in a task that a connector started by itself does not pass our guard and reaches the usual hook, with its text. (tested)
