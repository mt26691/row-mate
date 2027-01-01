# tokio, arrow and memory

## tokio 1.55.1

- A task that was woken last sits in the LIFO slot of its worker, and no other worker can take it from there. So code that wakes a task and then blocks its thread leaves the task stranded until it returns. Our `RowSink` avoids it, see `runtime/src/run.rs`. (source, `worker.rs`)
- With the clock paused, `Instant::now()` stands still until every task waits. Tests that need a real server must not pause it. (tested)

- The paused clock also stands still while a thread of `spawn_blocking` is busy. A test that holds one with a lock and sleeps waits for ever. (tested)
- `select!` keeps what a branch returns until its handler is done. If that borrows a field, such as the `Permit` of `Sender::reserve`, no other handler can change `self`. (compiler)

## Panics in Rust 1.100.1

- `panic::take_hook` panics on a thread that is already panicking, which ends the process. `runtime/src/guard.rs` asks first. (source, not provoked in a test)
- A panic in a task that a connector started by itself does not pass our guard and reaches the usual hook, with its text. (tested)

## Memory

- `arrow` 60.3.0: `Buffer::capacity()` of a buffer over `bytes::Bytes` is only the length that it shows, and `shrink_to_fit` does nothing on a shared `Arc`. (source)
- The allocator of glibc keeps what was freed, for each thread on its own. Without `malloc_trim` the process held two to three times our cap of results. The call keeps other threads from allocating for 5 to 11 ms with 200 MB in use. (measured, `runtime/tests/resident.rs`)
