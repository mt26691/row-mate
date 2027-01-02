# tokio, arrow, memory and sockets

## tokio 1.55.1

- A task that was woken last sits in the LIFO slot of its worker, and no other worker can take it from there. So code that wakes a task and then blocks its thread leaves the task stranded until it returns. Our `RowSink` avoids it, see `runtime/src/run.rs`. (source, `worker.rs`)
- With the clock paused, `Instant::now()` stands still until every task waits. Tests that need a real server must not pause it. (tested)

- A thread of `spawn_blocking` has a stack of 2 MB, and overflowing it ends the whole process, not the task. Following a column through 170 `FULL JOIN … USING` with 60 calls around it did that in a debug build, on 15 to 19. What calls itself for everything inside of something else gets a thread with a stack of its own, as in `facts.rs`. A release build was not tried. (tested)
- The paused clock also stands still while a thread of `spawn_blocking` is busy. A test that holds one with a lock and sleeps waits for ever. (tested)
- `tokio::time::advance` does not wait for such a thread. A test that moves the clock past a limit while a thread writes sees the limit pass, on a busy machine only. Move it in small steps, with some real time between them. (tested at load 27: `work_that_hangs_takes_no_more_than_two_threads`)
- `select!` keeps what a branch returns until its handler is done. If that borrows a field, such as the `Permit` of `Sender::reserve`, no other handler can change `self`. (compiler)

## Panics in Rust 1.100.1

- `panic::take_hook` panics on a thread that is already panicking, which ends the process. `runtime/src/guard.rs` asks first. (source, not provoked in a test)
- A panic in a task that a connector started by itself does not pass our guard and reaches the usual hook, with its text. (tested)

## Memory

- `arrow` 60.3.0: `Buffer::capacity()` of a buffer over `bytes::Bytes` is only the length that it shows, and `shrink_to_fit` does nothing on a shared `Arc`. (source)
- The allocator of glibc keeps what was freed, for each thread on its own. Without `malloc_trim` the process held two to three times our cap of results. The call keeps other threads from allocating for 5 to 11 ms with 200 MB in use. (measured, `runtime/tests/resident.rs`)

## Locks and Unix sockets

Rust 1.100.1, tokio 1.55.1, Linux. Used in `desktop/src/single.rs`.

- `File::try_lock` is `flock`, also on macOS. (source) The system lets go of it with the last handle, `kill -9` included, and two handles of one process are in each other's way like two processes. (tested)
- The file of a socket stays after its process, and then connecting is refused. `bind` fails as long as it is there, so only the holder of a lock may remove it. (tested)
- The path of a socket has less than 108 bytes on Linux and 104 on macOS. `SocketAddr::from_pathname` says whether one fits. What counts is the path that is given, so a link to the folder at a short path is enough, for `bind` and for `connect`. (source; tested on Linux)
- `UnixStream::peer_cred` gives the person at the other end, from the system. For who connects, it is the person who called `listen`. tokio has it for macOS too. (source; tested on Linux with another user, both ways) `UnixStream::pair` tells the own number without `unsafe`.
- A stopped process still gets connections, because the system takes them for it. Only an answer proves that somebody is there. (tested with `SIGSTOP`)
