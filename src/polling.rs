use crate::failure::StepError;
use crate::options::PollingOptions;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum AttemptError {
    NotYet(StepError),
    Fatal(StepError),
}

pub type AttemptResult = Result<(), AttemptError>;

impl AttemptError {
    pub fn into_error(self) -> StepError {
        match self {
            Self::NotYet(error) | Self::Fatal(error) => error,
        }
    }

    /// A check that did not hold, yet: polling may try again.
    pub fn not_yet(message: impl Into<String>) -> Self {
        Self::NotYet(StepError::assertion(message))
    }

    /// A check that did not hold and cannot change before the next attempt.
    pub fn assertion(message: impl Into<String>) -> Self {
        Self::Fatal(StepError::assertion(message))
    }

    /// The step itself is wrong: no attempt can fix it.
    pub fn input(message: impl Into<String>) -> Self {
        Self::Fatal(StepError::input(message))
    }
}

impl From<StepError> for AttemptError {
    fn from(error: StepError) -> Self {
        Self::Fatal(error)
    }
}

/// Which way an armed modifier paces its assertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PollMode {
    /// Passes at the first pass.
    Within,
    /// Fails at the first miss, passes once the whole period went by.
    Hold,
}

impl PollMode {
    /// The word of the step, and `poll` in the event stream.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Within => "within",
            Self::Hold => "hold",
        }
    }
}

pub struct Polling<'a> {
    pub mode: PollMode,
    assertion: &'a str,
    started: tokio::time::Instant,
    deadline: tokio::time::Instant,
    timeout: Duration,
    interval: Duration,
    attempts: u64,
}

impl<'a> Polling<'a> {
    pub fn new(assertion: &'a str, options: &PollingOptions, mode: PollMode) -> Self {
        let started = tokio::time::Instant::now();
        Self {
            mode,
            assertion,
            started,
            deadline: started + options.timeout,
            timeout: options.timeout,
            interval: options.interval,
            attempts: 0,
        }
    }

    /// Whether a held check starting now is the one that ends the period.
    /// Asked before the check: one that starts earlier and returns later is
    /// not the last.
    pub fn is_last(&self) -> bool {
        tokio::time::Instant::now() >= self.deadline
    }

    /// Sleeps between two held checks, never past the end of the period.
    pub async fn pause(&self) {
        let left = self
            .deadline
            .saturating_duration_since(tokio::time::Instant::now());
        tokio::time::sleep(left.min(self.interval)).await;
    }

    /// The failure of a held assertion: attempt `attempt`, started at
    /// `checked`, missed. Keeps the class of the miss.
    pub fn broken(
        &self,
        checked: tokio::time::Instant,
        attempt: u64,
        error: StepError,
    ) -> StepError {
        let held = checked
            .saturating_duration_since(self.started)
            .min(self.timeout);
        let period = self.timeout.as_secs();
        error.wrap(|message| {
            // A message of several lines keeps its own alignment.
            let gap = if message.contains('\n') { '\n' } else { ' ' };
            format!(
                "held {:.1} s of {period} s, failed on attempt {attempt}:{gap}{message}",
                held.as_secs_f64()
            )
        })
    }

    /// Takes the timeout and interval of other options. The deadline stays
    /// counted from the poll's start.
    pub fn retarget(&mut self, options: &PollingOptions) {
        self.deadline = self.started + options.timeout;
        self.timeout = options.timeout;
        self.interval = options.interval;
    }

    /// Sleeps before the next attempt, or fails once the deadline has passed.
    /// The failure keeps the class of the last attempt's: an assertion that
    /// never held is `assertion`, a server that stayed down is `transport`.
    pub async fn after_not_yet(&mut self, last: &StepError) -> Result<(), StepError> {
        self.attempts += 1;
        let now = tokio::time::Instant::now();
        if now >= self.deadline {
            let elapsed = now.saturating_duration_since(self.started);
            return Err(StepError::new(
                last.kind,
                format!(
                    "{} did not pass within {:?} (interval {:?}, {} attempts, elapsed {:?}): {}",
                    self.assertion, self.timeout, self.interval, self.attempts, elapsed, last
                ),
            )
            .with_diagnostics(last.diagnostics.clone())
            .with_handle(last.handle));
        }
        tokio::time::sleep((self.deadline - now).min(self.interval)).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::PollingOptions;
    use std::time::Duration;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn wakes_for_a_final_attempt_at_the_deadline() {
        let options = PollingOptions {
            timeout: Duration::from_millis(250),
            interval: Duration::from_millis(100),
        };
        let started = Instant::now();
        let mut polling = Polling::new("variable assertion", &options, PollMode::Within);

        assert!(
            polling
                .after_not_yet(&StepError::assertion("first"))
                .await
                .is_ok()
        );
        assert_eq!(Instant::now() - started, Duration::from_millis(100));
        assert!(
            polling
                .after_not_yet(&StepError::assertion("second"))
                .await
                .is_ok()
        );
        assert_eq!(Instant::now() - started, Duration::from_millis(200));
        assert!(
            polling
                .after_not_yet(&StepError::assertion("third"))
                .await
                .is_ok()
        );
        assert_eq!(Instant::now() - started, Duration::from_millis(250));

        let error = polling
            .after_not_yet(&StepError::assertion("still missing"))
            .await
            .unwrap_err();
        assert!(error.message.contains("4 attempts"), "{error}");
        assert!(error.message.contains("still missing"), "{error}");
        assert_eq!(error.kind, crate::failure::FailureKind::Assertion);
    }

    #[tokio::test(start_paused = true)]
    async fn a_held_check_that_straddles_the_deadline_is_not_the_last() {
        let options = PollingOptions {
            timeout: Duration::from_secs(1),
            interval: Duration::from_millis(400),
        };
        let started = Instant::now();
        let polling = Polling::new("echo assertion", &options, PollMode::Hold);

        tokio::time::advance(Duration::from_millis(900)).await;
        assert!(!polling.is_last());
        // The check takes longer than what is left of the period.
        tokio::time::advance(Duration::from_millis(300)).await;
        polling.pause().await;
        assert!(polling.is_last());
        assert_eq!(Instant::now() - started, Duration::from_millis(1200));
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_keeps_the_handle_and_diagnostics_of_the_last_attempt() {
        let options = PollingOptions {
            timeout: Duration::ZERO,
            interval: Duration::from_millis(100),
        };
        let mut polling = Polling::new("echo assertion", &options, PollMode::Within);
        let last = StepError::assertion("missing")
            .with_diagnostics(vec!["dump".into()])
            .with_handle(Some((1, 7)));
        let error = polling.after_not_yet(&last).await.unwrap_err();
        assert_eq!(error.handle, Some((1, 7)));
        assert_eq!(error.diagnostics, ["dump"]);
    }
}
