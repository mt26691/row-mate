//! Many tables, seen from the wire: what counts is how often we ask, and not how long it takes here.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{fs, mem};

use tandem_connector_api::{Partition, SourceConfig};
use tandem_testkit::Login;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::sleep_until;

use super::*;
use crate::catalog::code;

/// Stands between us and the server, counts the texts that we send, and can be far away.
struct Wire {
    login: Login,
    texts: Arc<AtomicUsize>,
}

impl Wire {
    /// `way` is how long a message needs in one direction.
    async fn to(mut login: Login, way: Duration) -> Self {
        let texts = Arc::new(AtomicUsize::new(0));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let SourceConfig::Postgres(config) = &mut login.config else {
            panic!("not PostgreSQL")
        };
        let server = (config.host.clone(), config.port);
        config.port = listener.local_addr().unwrap().port();
        let counter = texts.clone();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let server = TcpStream::connect(&server).await.unwrap();
                let _ = (client.set_nodelay(true), server.set_nodelay(true));
                let ((from, to), (back, server)) = (client.into_split(), server.into_split());
                tokio::spawn(carry(from, server, way, Some(counter.clone())));
                tokio::spawn(carry(back, to, way, None));
            }
        });
        Self { login, texts }
    }

    fn texts(&self) -> usize {
        self.texts.swap(0, Ordering::Relaxed)
    }
}

async fn carry(
    mut from: OwnedReadHalf,
    mut to: OwnedWriteHalf,
    way: Duration,
    texts: Option<Arc<AtomicUsize>>,
) {
    let (send, mut receive) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        while let Some((at, bytes)) = receive.recv().await {
            sleep_until(at).await;
            if to.write_all(&bytes).await.is_err() {
                break;
            }
        }
    });
    // The first message of a session has no kind in front.
    let (mut pending, mut is_first) = (Vec::new(), true);
    let mut buffer = vec![0; 1 << 16];
    while let Ok(length @ 1..) = from.read(&mut buffer).await {
        let bytes = &buffer[..length];
        if let Some(texts) = &texts {
            pending.extend(bytes);
            loop {
                let kind = usize::from(!is_first);
                let Some(size) = pending.get(kind..kind + 4) else {
                    break;
                };
                let end = kind + u32::from_be_bytes(size.try_into().unwrap()) as usize;
                if pending.len() < end {
                    break;
                }
                if !is_first && pending[0] == b'Q' {
                    texts.fetch_add(1, Ordering::Relaxed);
                }
                is_first = false;
                pending.drain(..end);
            }
        }
        let _ = send.send((tokio::time::Instant::now() + way, bytes.to_vec()));
    }
}

/// Notes when each piece arrives.
struct Timed {
    began: Instant,
    pieces: Vec<(Duration, CatalogPart)>,
}

impl CatalogSink for Timed {
    fn take(&mut self, part: CatalogPart) {
        self.pieces.push((self.began.elapsed(), part));
    }
}

impl Timed {
    async fn read(session: &PostgresSession, schema: &str) -> Self {
        let mut timed = Self {
            began: Instant::now(),
            pieces: Vec::new(),
        };
        assert_eq!(read_into(session, schema, &mut timed).await, Ok(()));
        timed
    }

    fn when(&self, at: Option<usize>) -> Duration {
        at.and_then(|at| self.pieces.get(at)).unwrap().0
    }

    fn sizes(&self) -> Vec<usize> {
        let sizes = self.pieces.iter().filter_map(|(_, piece)| match piece {
            CatalogPart::Relations(some) => Some(some.len()),
            _ => None,
        });
        sizes.collect()
    }

    fn whole(&mut self) -> Whole {
        let pieces = mem::take(&mut self.pieces).into_iter();
        Whole::of(Pieces(pieces.map(|(_, piece)| piece).collect()))
    }
}

fn count(all: &[Partition]) -> usize {
    let below = all.iter().filter_map(|one| one.partitions.as_ref());
    all.len() + below.map(|one| count(&one.all)).sum::<usize>()
}

/// A table with 400 partitions, one of which has two of its own.
const PARTITIONED: &str = "\
    CREATE TABLE attempts (id bigint, at date, shard int, PRIMARY KEY (id, at, shard)) PARTITION BY RANGE (at);
    DO $$ BEGIN FOR n IN 1..398 LOOP
        EXECUTE format('CREATE TABLE attempts_%s PARTITION OF attempts FOR VALUES FROM (%L) TO (%L)',
            n, date '2000-01-01' + n * 30, date '2000-01-01' + n * 30 + 30);
    END LOOP; END $$;
    CREATE TABLE attempts_s PARTITION OF attempts FOR VALUES FROM ('2040-01-01') TO ('2050-01-01')
        PARTITION BY LIST (shard);
    CREATE TABLE attempts_s_1 PARTITION OF attempts_s FOR VALUES IN (1);
    CREATE TABLE attempts_s_2 PARTITION OF attempts_s FOR VALUES IN (2, 3);
    CREATE TABLE attempts_d PARTITION OF attempts DEFAULT;";

/// An extension such as `postgis` puts hundreds of functions beside the tables.
const FLOOD: &str = "\
    DO $$ BEGIN FOR n IN 1..1000 LOOP
        EXECUTE format('CREATE FUNCTION st_%s(int) RETURNS int LANGUAGE sql AS ''SELECT 1''', n);
    END LOOP; END $$;";

#[tokio::test]
async fn many_tables_are_read_with_few_questions() {
    on_each_version(async |db| {
        db.execute(
            "CREATE PROCEDURE make(name text, count int) LANGUAGE plpgsql AS $$ BEGIN FOR n IN 1..count LOOP
                 EXECUTE format('CREATE TABLE %s_%s (id int PRIMARY KEY, a int DEFAULT 1)', name, n);
             END LOOP; END $$",
        )
        .await;
        db.execute("CALL make('a', 50)").await;
        db.execute(PARTITIONED).await;
        db.execute(FLOOD).await;
        let wire = Wire::to(db.login(), Duration::ZERO).await;
        let session = session(&wire.login).await;
        wire.texts();
        let few = read(&session, "public").await;
        let for_few = wire.texts();
        assert_eq!(few.relations.len(), 51);
        let partitions = few.relation("attempts").partitions.as_ref().unwrap();
        assert_eq!((partitions.all.len(), count(&partitions.all)), (400, 402));
        assert_eq!(few.functions.unwrap().len(), 1_001);

        db.execute("CALL make('b', 1000)").await;
        let mut many = Timed::read(&session, "public").await;
        let for_many = wire.texts();
        // The first ones soon, and the later ones in few pieces.
        assert_eq!(many.sizes(), [100, 200, 400, 351]);
        // One question for each further piece.
        assert_eq!(for_many, for_few + 3);
        assert!(for_few <= 10, "{for_few} questions");
        let many = many.whole();
        assert_eq!(many.relations.len(), 1_051);
        assert!(many.relations.iter().all(|one| one.keys.len() == 1 && one.indexes.is_empty()));

        // Every table has two types that are not worth a word. The server has to find that out without looking at all
        // types for each of them, and this is the same on a busy machine, unlike its time.
        let public = db.value("SELECT 'public'::regnamespace::oid").await.parse().unwrap();
        for question in [code::types(public), code::functions(public)] {
            let before = pages(&db, &session).await;
            session.client.simple_query(&question).await.unwrap();
            let pages = pages(&db, &session).await - before;
            assert!(pages < 20_000, "{pages} pages for {question}");
        }
    })
    .await;
}

/// What the sessions of this database have made the server look at.
async fn pages(db: &Database, session: &PostgresSession) -> u64 {
    rows(session, "SELECT pg_stat_force_next_flush()").await;
    let pages =
        "SELECT blks_hit + blks_read FROM pg_stat_database WHERE datname = current_database()";
    db.value(pages).await.parse().unwrap()
}

/// What the process of this session has used of a processor.
async fn work(session: &PostgresSession) -> Duration {
    let pid = rows(session, "SELECT pg_backend_pid()").await.remove(0);
    let times = fs::read_to_string(format!("/proc/{pid}/schedstat")).unwrap();
    let nanoseconds = times.split(' ').next().unwrap().parse().unwrap();
    Duration::from_nanos(nanoseconds)
}

/// Needs Linux and a server on this machine. Making the tables takes half a minute for each version.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures"]
async fn how_long_5_000_tables_take() {
    on_each_version(async |db| {
        db.execute(
            "CREATE TYPE status AS ENUM ('new', 'failed');
             CREATE TABLE customers (id bigint PRIMARY KEY, email text NOT NULL);
             CREATE PROCEDURE make() LANGUAGE plpgsql AS $$ BEGIN FOR n IN 1..4998 LOOP
                 EXECUTE format('CREATE TABLE archive_%1$s (
                     id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer bigint REFERENCES customers,
                     status status NOT NULL DEFAULT ''new'', amount numeric(12, 2) DEFAULT 0,
                     tax numeric(12, 2) GENERATED ALWAYS AS (amount * 0.1) STORED, note text, tags text[] DEFAULT ''{}'',
                     payload jsonb, c9 text, c10 text, c11 text, c12 text, c13 int, c14 int, c15 int, c16 varchar(40),
                     c17 varchar(80), c18 boolean DEFAULT false, made timestamptz DEFAULT now(), changed timestamptz);
                     CREATE INDEX ON archive_%1$s (customer, made);
                     CREATE INDEX ON archive_%1$s (lower(note)) WHERE status = ''failed'';
                     COMMENT ON TABLE archive_%1$s IS ''Moved away, part %1$s'';
                     COMMENT ON COLUMN archive_%1$s.amount IS ''Before tax''', n);
                 IF n % 100 = 0 THEN COMMIT; END IF;
             END LOOP; END $$",
        )
        .await;
        db.execute("CALL make()").await;
        db.execute(PARTITIONED).await;
        db.execute(FLOOD).await;
        db.execute("ANALYZE pg_class, pg_attribute, pg_index, pg_constraint, pg_attrdef").await;
        for (what, way) in [("here", 0), ("50 ms away", 25)] {
            let wire = Wire::to(db.login(), Duration::from_millis(way)).await;
            // The second time the server knows its own tables already.
            for again in ["", ", again"] {
                let session = session(&wire.login).await;
                if !again.is_empty() {
                    Timed::read(&session, "public").await;
                }
                let before = work(&session).await;
                wire.texts();
                let mut timed = Timed::read(&session, "public").await;
                let (texts, pieces) = (wire.texts(), timed.sizes().len());
                let work = work(&session).await - before;
                let all = timed.when(timed.pieces.len().checked_sub(1));
                println!(
                    "{} {what}{again}: the first tables after {:?}, all after {all:?}, {texts} texts for {pieces} pieces, \
                     and the server worked {work:?}",
                    db.version(),
                    timed.when(Some(0)),
                );
                let whole = timed.whole();
                assert_eq!(whole.relations.len(), 5_000);
                assert_eq!(whole.relations.iter().map(|one| one.known_columns().len()).sum::<usize>(), 99_965);
            }
        }
    })
    .await;
}
