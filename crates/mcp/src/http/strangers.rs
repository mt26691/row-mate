use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

/// So many wrong tokens are answered at once.†
const FREE: usize = 10;
const WITHIN: Duration = Duration::from_secs(60);

/// When somebody showed a token that nobody has. Who it was cannot be known, so all of them are counted together.
#[derive(Debug, Default)]
pub(super) struct WrongTokens(VecDeque<Instant>);

impl WrongTokens {
    /// Counts one more, and says whether its answer has to wait.
    pub(super) fn one_more(&mut self, now: Instant) -> bool {
        self.0.retain(|at| now.duration_since(*at) < WITHIN);
        let too_many = self.0.len() >= FREE;
        if too_many {
            self.0.pop_front();
        } else if self.0.len() + 1 == FREE {
            tracing::warn!("{FREE} wrong tokens in a minute, the next ones have to wait");
        }
        self.0.push_back(now);
        too_many
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_without_wrong_tokens_makes_up_for_everything() {
        let mut wrong = WrongTokens::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        for second in 0..10 {
            assert!(!wrong.one_more(at(second)));
        }
        assert!(wrong.one_more(at(10)));
        assert!(wrong.one_more(at(59)));
        // Of the last ten, those from 2 to 9 are still there, and the two that had to wait.
        assert!(wrong.one_more(at(60)));
        assert!(!wrong.one_more(at(120)));
    }

    #[test]
    fn a_client_that_tries_every_ten_seconds_never_waits() {
        let mut wrong = WrongTokens::default();
        let start = Instant::now();
        for number in 0..100 {
            assert!(!wrong.one_more(start + Duration::from_secs(10 * number)));
        }
    }
}
