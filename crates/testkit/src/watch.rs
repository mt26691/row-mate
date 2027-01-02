use std::fs;
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

/// Measures this thread, for a test that promises a time. What the thread waits for a core that others have is left
/// out, or a busy machine would be measured and not Tandem.
///
/// Only Linux counts that. Elsewhere both answers are the time on the clock, and a promise is then checked more
/// strictly and never less.
pub struct Watch {
    thread: ThreadId,
    begun: Instant,
    counted: Option<Counted>,
}

/// What the system has counted for a thread since it began.
#[derive(Clone, Copy)]
struct Counted {
    worked: Duration,
    waited: Duration,
}

impl Watch {
    pub fn start() -> Self {
        // The system brings the first number up to date when a thread gives its core away.
        thread::yield_now();
        let begun = Instant::now();
        Self {
            thread: thread::current().id(),
            begun,
            // After the clock here and before it in `elapsed`, so that no wait is left out that was not in the time.
            counted: Counted::now(),
        }
    }

    /// The time since the start, without the wait for a core. Whatever else the thread waits for is in it, such as a
    /// lock or a file.
    pub fn elapsed(&self) -> Duration {
        let waited = self.since().map(|since| since.waited);
        self.begun
            .elapsed()
            .saturating_sub(waited.unwrap_or_default())
    }

    /// What the thread has computed since the start. Says nothing about what it has waited for.
    pub fn worked(&self) -> Duration {
        thread::yield_now();
        self.since()
            .map_or_else(|| self.begun.elapsed(), |since| since.worked)
    }

    fn since(&self) -> Option<Counted> {
        let here = thread::current().id();
        assert_eq!(
            here, self.thread,
            "a watch measures the thread that started it"
        );
        let (before, now) = (self.counted?, Counted::now()?);
        Some(Counted {
            worked: now.worked.saturating_sub(before.worked),
            waited: now.waited.saturating_sub(before.waited),
        })
    }
}

impl Counted {
    /// `None` if this system does not count.
    fn now() -> Option<Self> {
        Self::read(&fs::read_to_string("/proc/thread-self/schedstat").ok()?)
    }

    fn read(text: &str) -> Option<Self> {
        let mut numbers = text.split_whitespace().map(|number| number.parse().ok());
        let mut next = || numbers.next().flatten().map(Duration::from_nanos);
        let (worked, waited) = (next()?, next()?);
        // A kernel that was built without the counting writes zeros. A thread that asks has worked.
        (!worked.is_zero()).then_some(Self { worked, waited })
    }
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;

    use super::*;

    const LONG: Duration = Duration::from_millis(20);

    fn compute(time: Duration) {
        let start = Watch::start();
        while start.worked() < time {
            black_box((0..10_000_u64).map(black_box).sum::<u64>());
        }
    }

    #[test]
    fn work_is_in_both_and_a_pause_only_in_the_time() {
        let watch = Watch::start();
        compute(LONG);
        assert!(watch.worked() >= LONG && watch.elapsed() >= LONG);
        let watch = Watch::start();
        thread::sleep(LONG);
        assert!(watch.elapsed() >= LONG);
        let worked = watch.worked();
        let is_counted = watch.counted.is_some();
        assert!(!is_counted || worked < LONG / 2, "{worked:?}");
    }

    /// Three threads for each core are a busy machine.
    #[test]
    fn the_wait_for_a_core_is_in_neither() {
        let cores = thread::available_parallelism().unwrap().get();
        let all: Vec<_> = (0..3 * cores)
            .map(|_| {
                thread::spawn(|| {
                    let (clock, watch) = (Instant::now(), Watch::start());
                    compute(LONG);
                    let (elapsed, worked) = (watch.elapsed(), watch.worked());
                    (watch.counted.is_some(), clock.elapsed(), elapsed, worked)
                })
            })
            .collect();
        let all = all.into_iter().map(|one| one.join().unwrap());
        let (is_counted, clock, elapsed, worked) = all.max_by_key(|one| one.1).unwrap();
        println!("{clock:?} on the clock, {elapsed:?} without the wait, {worked:?} of work");
        if is_counted {
            assert!(elapsed + LONG / 2 < clock && worked + LONG / 2 < clock);
        }
    }

    #[test]
    fn a_system_that_does_not_count_is_noticed() {
        let read = |text| Counted::read(text).map(|now| (now.worked, now.waited));
        let (one, two) = (Duration::from_nanos(1), Duration::from_nanos(2));
        assert_eq!(read("1 2 3\n"), Some((one, two)));
        for text in ["0 0 0\n", "", "1", "1 x 3\n"] {
            assert_eq!(read(text), None, "{text:?}");
        }
    }

    /// Then nothing is left out, or a slow program would pass where nobody counts.
    #[test]
    fn where_nobody_counts_it_is_the_clock() {
        let mut watch = Watch::start();
        watch.counted = None;
        thread::sleep(LONG);
        assert!(watch.worked() >= LONG && watch.elapsed() >= LONG);
    }

    #[test]
    #[should_panic(expected = "a watch measures the thread that started it")]
    fn it_does_not_measure_another_thread() {
        let watch = Watch::start();
        let there = thread::spawn(move || watch.worked()).join();
        std::panic::resume_unwind(there.unwrap_err());
    }
}
