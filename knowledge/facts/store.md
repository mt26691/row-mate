# SQLite and keychain facts

Checked on 2027-01-01 on Linux with `rusqlite` 0.44.0 and its bundled SQLite 3.55.0, `keyring` 4.2.0 and `keyring-core` 1.1.1.

## SQLite

- **Opening and closing `tandem.db` a second time gives up SQLite's lock**, even if it was only read. Such locks belong to the process, not to the file handle. A second process could then open it at once. Never use `fs::copy` or `File::open` on it while it is open. `stat` and `chmod` are fine. (tested, `/proc/locks`)
- An empty file counts as a new database, and SQLite deletes the journal beside one. Lost data would look like a first start. (source, tested)
- Closing the last connection moves the journal into the data file, also if we only looked at the version. `SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE` prevents it, but then an empty `-wal` stays behind where there was none. (tested)
- With `locking_mode = EXCLUSIVE`, set before the first read, there is no `-shm` file, and a second process gets `SQLITE_BUSY` even for reading. (tested)
- Journals get the permissions of the data file. `VACUUM INTO` creates its file with 0644, or keeps those of an empty file that is there already. (tested)
- In WAL mode, a database in a read-only folder cannot even be read: `SQLITE_READONLY_DIRECTORY`. (tested)
- On a disk mounted read-only it is another error: the exclusive lock fails with `SQLITE_IOERR_LOCK` (3850), and `Store::open` says `NotReadable`. (tested with a read-only bind mount)
- **Reading there anyway** takes one of two ways. `file:…?immutable=1` works for a database that was closed well, and **silently leaves out the journal** that a crash left: what was saved last is missing. The VFS `unix-none` with `locking_mode = EXCLUSIVE` reads the journal too, but fails where there is none. (tested, `store/src/tests/going_on.rs`)
- **What does not fit into 2 MB of cache while sorting goes into an unnamed file in the system's temporary folder**, so tab texts got out of the data folder by `ORDER BY`. `temp_store = MEMORY` prevents it. (tested with `strace` and `/proc/self/io`)
- A process that has the file open goes on writing after the folder was made read-only, moved or deleted. In WAL mode SQLite does not notice, and the text is in a file that nobody finds. `SQLITE_FCNTL_HAS_MOVED` tells. (source, tested)
- `VACUUM INTO` takes the version and the journal's content along, refuses a file with something in it, and puts a `-journal` beside it while it works. Its name can be a URI, so write each byte as `%XX` if the path may hold `?`, `#` or `%`. (tested)
- A full disk is `SQLITE_FULL`. A file that may not grow (`RLIMIT_FSIZE`) is `SQLITE_IOERR_WRITE`. After both, the same connection works again as soon as there is room, and nothing of the transaction is left. (tested)
- The bundled build turns foreign keys on, unlike SQLite itself. `PRAGMA foreign_keys` is ignored inside a transaction. (source, tested)
- `execute_batch` steps every statement once. The result of a `SELECT` or of `PRAGMA foreign_key_check` in it is lost without an error. (source)
- `rusqlite` refuses a `u64` above `i64::MAX`, and its errors for a file that cannot be opened contain the path. (source)
- `quick_check` takes 0.1 s for 100 MB from the cache, in a debug build. It is the only thing that finds a broken page in a table nobody reads. (tested)
- `serde` cannot write a `PathBuf` that is not UTF-8. (tested)
- **What is deleted stays in the file** until its page is used again, and in the journal until it is written over. `PRAGMA secure_delete = ON` and, after the commit, `PRAGMA wal_checkpoint(TRUNCATE)` take it out of both. Without either of them, the hash of a token that was revoked is still found. (tested with `cat`, `store/src/tests/saved_agents.rs`)

**To make a disk fail for root,** whom file modes do not stop: `unshare --map-root-user --mount` gives a process a space of its own, in which it may mount a tmpfs of 256 KB, or a folder read-only with `mount --bind` and `remount,ro,bind`. Remounting it writable works while the store is open, and read-only does not (`EBUSY`). For a process that runs, `prlimit --pid … --fsize=N:unlimited` with `SIGXFSZ` ignored. In the first second of our app that kills it with `SIGBUS` about every second time, probably because the limit also holds for the shared memory that the window is drawn into; a full disk does not do that. All of it needs no root, unless the system forbids user namespaces. (tested)

**Saving costs,** in a release build on a virtual disk with ext4. It is mounted with `nobarrier`, so `fsync` is cheaper here than on a real machine, where each save waits for the disk a few milliseconds more. Other work kept the four cores busy. (measured, `store/src/tests/speed.rs`)

| One key in | Middle of 40 | Longest | Written |
| --- | --- | --- | --- |
| one of 200 tabs of 2 KB | 0.2 to 0.4 ms | 7 ms | 8 KB |
| a tab of 5 MB | 25 ms | 73 ms | 10 MB |
| a small tab beside one of 5 MB | 0.1 ms | 3 ms | 8 KB |

Reading 200 tabs and one of 5 MB at the start takes 19 ms. After a start or an error the first save compares with the file, which takes 20 ms more and writes nothing that is the same.

**The log of agents,** in a debug build on a machine with a load of 27: (measured, `store/src/tests/speed.rs`)

| Calls in the log | File | Opening it | Recording one and its answer | The last 50 | Those of today |
| --- | --- | --- | --- | --- | --- |
| 1 | 0 MB | 0.5 ms | 0.7 ms, at most 9 | 0.3 ms | 0.1 ms |
| 100,000 | 25 MB | 93 ms | 0.9 ms, at most 13 | 1.2 ms | 0.4 ms |
| 1,000,000 | 255 MB | 0.7 s | 0.5 ms, at most 11 | 0.8 ms | 0.2 ms |

A call and its answer take 251 bytes for a short search, and 720 if both hold as many texts as they may, 200 bytes each. (measured in a test with 5,000 of each, on 2027-01-02)

Opening grows because `quick_check` reads the log too. A policy with 20,000 masked columns takes 0.2 s to save the first time and 0.15 s to read at the start.

## Keychain

- Without a keychain service, `Entry::new` returns `NoDefaultStore`. **The connection is made once per process**, so a service that starts later is not found until the app starts again. (source; the error tested with and without D-Bus)
- `delete_credential` gives `NoEntry` if there is nothing. (source)
- `NoEntry` is the only answer that means "works and has nothing". On Linux a locked keychain also gives it for an entry that does not exist, and an error for one that does. (tested with gnome-keyring 46.1)
- Unlocking waits for the human without a limit, and the one lock of the library is held meanwhile, so all other calls wait too. (source)
- `BadEncoding` and `BadDataFormat` contain the password, and `{:?}` prints it. Log only the kind of an error. (source)
- At trace level `keyring`, `secret-service` and `zbus` log the service and the account, never the password. (tested)
- Other programs can list service and account without unlocking anything. Put no host or name in them. (unverified; gnome-keyring keeps only hashes of them in its file, tested)
- The dialog of gnome-keyring stays on the screen when the program that asked for it has ended. (tested with `gcr-prompter` 3.41)
- To try it all without installing anything: `apt-get download gnome-keyring gcr` and their libraries, unpack them with `dpkg -x`, start a `dbus-daemon` with a `servicedir` that starts `gcr-prompter`, and the daemon with `--unlock` or without. The real dialog then appears on Xvfb and takes keys from `xdotool`. (tested)
- **If the human closes the dialog of a locked keychain,** the call ends with `NoAccess`, and the next call opens the dialog again. So `RemoveSource` with `leave_password` does not ask the keychain at all: the person has just said no. (the keychain tested with the app and gnome-keyring 46.1)
- **How long an entry may be:** on Windows 2560 bytes, and `set_password` writes UTF-16, so 1280 units. More ends as `TooLong` before anything is written. (source, `windows-native-keyring-store` 1.1.0) The stores for macOS and for the Secret Service have no limit of their own. (source, `apple-native-keyring-store` 1.0.3 and `zbus-secret-service-keyring-store` 1.0.1) gnome-keyring 46.1 took 1 MB and gave it back. (tested) Ours has up to 364 units around the password, so 900 are left. (tested, `store/src/tests/logins.rs`)
- **What a person sees** in an entry is its content as it is, with `\"` and `\\` for quotes and backslashes in the password. `secret-tool lookup service Tandem username ACCOUNT` prints it. Neither host nor role nor account is in the clear in the file of gnome-keyring. (tested on 2027-01-02 with gnome-keyring 46.1 and the program from `Store::save_password`; not on a Mac)
- **`serde` reads a struct from a list too:** `["host",5432,"role","x"]` is as good as an object with the four names, also with `deny_unknown_fields`. Whoever wants the object only has to look at the first character. (tested, `serde_json` as pinned) An error of `serde_json` can quote a value, so it never goes into a log. (source)
- macOS ties an entry to the signature of the program that made it. A new unsigned build probably asks the human again. (unverified)
