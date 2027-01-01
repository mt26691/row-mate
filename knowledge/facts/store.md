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
- The bundled build turns foreign keys on, unlike SQLite itself. `PRAGMA foreign_keys` is ignored inside a transaction. (source, tested)
- `execute_batch` steps every statement once. The result of a `SELECT` or of `PRAGMA foreign_key_check` in it is lost without an error. (source)
- `rusqlite` refuses a `u64` above `i64::MAX`, and its errors for a file that cannot be opened contain the path. (source)
- `quick_check` takes 0.1 s for 100 MB from the cache, in a debug build. It is the only thing that finds a broken page in a table nobody reads. (tested)
- `serde` cannot write a `PathBuf` that is not UTF-8. (tested)

## Keychain

- Without a keychain service, `Entry::new` returns `NoDefaultStore`. **The connection is made once per process**, so a service that starts later is not found until the app starts again. (source; the error tested with and without D-Bus)
- `NoEntry` is the only answer that means "works and has nothing". On Linux a locked keychain also gives it for an entry that does not exist, and an error for one that does. (tested with gnome-keyring 46.1)
- Unlocking waits for the human without a limit, and the one lock of the library is held meanwhile, so all other calls wait too. (source)
- `BadEncoding` and `BadDataFormat` contain the password, and `{:?}` prints it. Log only the kind of an error. (source)
- At trace level `keyring`, `secret-service` and `zbus` log the service and the account, never the password. (tested)
- Other programs can list service and account without unlocking anything. Put no host or name in them. (unverified; gnome-keyring keeps only hashes of them in its file, tested)
- The dialog of gnome-keyring stays on the screen when the program that asked for it has ended. (tested with `gcr-prompter` 3.41)
- To try it all without installing anything: `apt-get download gnome-keyring gcr` and their libraries, unpack them with `dpkg -x`, start a `dbus-daemon` with a `servicedir` that starts `gcr-prompter`, and the daemon with `--unlock` or without. The real dialog then appears on Xvfb and takes keys from `xdotool`. (tested)
- macOS ties an entry to the signature of the program that made it. A new unsigned build probably asks the human again. (unverified)
