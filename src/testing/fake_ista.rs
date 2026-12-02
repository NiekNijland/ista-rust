use std::collections::VecDeque;
use std::future::ready;
use std::sync::{Mutex, MutexGuard, PoisonError};

use time::Date;

use crate::client::IstaClient;
use crate::data::{
    ConsumptionAverageResult, ConsumptionValuesResult, MonthlyConsumptionResult, Profile, Settings,
    UserValuesResult,
};
use crate::error::{Error, Result};
use crate::support::Stats;

/// An argument recorded by [`FakeIsta`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedArgument {
    /// A text argument such as a customer id.
    Text(String),
    /// A date argument.
    Date(Date),
    /// An integer argument such as a year.
    Integer(i64),
}

/// A call recorded by [`FakeIsta`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCall {
    /// Method name, for example `get_user_values`.
    pub method: String,
    /// Arguments of the call.
    pub arguments: Vec<RecordedArgument>,
}

#[derive(Debug, Default)]
struct FakeState {
    recorded_calls: Vec<RecordedCall>,
    user_values: VecDeque<UserValuesResult>,
    consumption_averages: VecDeque<ConsumptionAverageResult>,
    monthly_consumption: VecDeque<MonthlyConsumptionResult>,
    consumption_values: VecDeque<ConsumptionValuesResult>,
    profiles: VecDeque<Profile>,
    settings: VecDeque<Settings>,
    error: Option<Error>,
    stats: Stats,
}

/// In-memory [`IstaClient`] for tests: seed responses, force errors and assert calls.
///
/// ```
/// use ista::IstaClient;
/// use ista::testing::{FakeIsta, UserValuesResultFactory};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let fake = FakeIsta::new();
/// fake.seed_user_values_result(UserValuesResultFactory::make());
///
/// let result = fake.get_user_values().await.unwrap();
///
/// assert_eq!(result.customers.len(), 1);
/// fake.assert_called_times("get_user_values", 1);
/// # }
/// ```
#[derive(Debug, Default)]
pub struct FakeIsta {
    state: Mutex<FakeState>,
}

impl FakeIsta {
    /// Creates a fake without seeded data.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a `UserValues` result, consumed in FIFO order.
    pub fn seed_user_values_result(&self, result: UserValuesResult) -> &Self {
        self.state().user_values.push_back(result);
        self
    }

    /// Queues a consumption averages result, consumed in FIFO order.
    pub fn seed_consumption_average_result(&self, result: ConsumptionAverageResult) -> &Self {
        self.state().consumption_averages.push_back(result);
        self
    }

    /// Queues a monthly consumption result, consumed in FIFO order.
    pub fn seed_monthly_consumption_result(&self, result: MonthlyConsumptionResult) -> &Self {
        self.state().monthly_consumption.push_back(result);
        self
    }

    /// Queues a consumption values result, consumed in FIFO order.
    pub fn seed_consumption_values_result(&self, result: ConsumptionValuesResult) -> &Self {
        self.state().consumption_values.push_back(result);
        self
    }

    /// Queues a profile, consumed in FIFO order.
    pub fn seed_profile(&self, profile: Profile) -> &Self {
        self.state().profiles.push_back(profile);
        self
    }

    /// Queues settings, consumed in FIFO order.
    pub fn seed_settings(&self, settings: Settings) -> &Self {
        self.state().settings.push_back(settings);
        self
    }

    /// Makes every call fail with the given error.
    pub fn should_throw(&self, error: Error) -> &Self {
        self.state().error = Some(error);
        self
    }

    /// Replaces the reported statistics.
    pub fn seed_stats(&self, stats: Stats) -> &Self {
        self.state().stats = stats;
        self
    }

    /// All recorded calls in order.
    #[must_use]
    pub fn recorded_calls(&self) -> Vec<RecordedCall> {
        self.state().recorded_calls.clone()
    }

    /// Asserts that the method was called at least once.
    ///
    /// # Panics
    ///
    /// Panics when the method was not called.
    pub fn assert_called(&self, method: &str) {
        assert!(
            self.count_calls(method) >= 1,
            "Expected method [{method}] to have been called, but it was not."
        );
    }

    /// Asserts that the method was never called.
    ///
    /// # Panics
    ///
    /// Panics when the method was called.
    pub fn assert_not_called(&self, method: &str) {
        assert!(
            self.count_calls(method) == 0,
            "Expected method [{method}] to not have been called, but it was."
        );
    }

    /// Asserts that the method was called exactly `times` times.
    ///
    /// # Panics
    ///
    /// Panics when the call count differs.
    pub fn assert_called_times(&self, method: &str, times: usize) {
        let actual = self.count_calls(method);
        assert!(
            actual == times,
            "Expected method [{method}] to have been called {times} time(s), but it was called {actual} time(s)."
        );
    }

    fn count_calls(&self, method: &str) -> usize {
        self.state()
            .recorded_calls
            .iter()
            .filter(|call| call.method == method)
            .count()
    }

    fn record(&self, method: &str, arguments: Vec<RecordedArgument>) -> Result<()> {
        let mut state = self.state();
        state.recorded_calls.push(RecordedCall {
            method: method.to_owned(),
            arguments,
        });

        state.error.clone().map_or(Ok(()), Err)
    }

    fn take<T, Q>(
        &self,
        method: &str,
        arguments: Vec<RecordedArgument>,
        label: &str,
        queue: Q,
    ) -> Result<T>
    where
        Q: FnOnce(&mut FakeState) -> &mut VecDeque<T>,
    {
        self.record(method, arguments)?;

        queue(&mut self.state())
            .pop_front()
            .ok_or_else(|| Error::client(format!("No {label} seeded in FakeIsta")))
    }
}

fn text(value: &str) -> RecordedArgument {
    RecordedArgument::Text(value.to_owned())
}

impl IstaClient for FakeIsta {
    fn get_user_values(&self) -> impl Future<Output = Result<UserValuesResult>> + Send {
        ready(
            self.take("get_user_values", vec![], "UserValuesResult", |s| {
                &mut s.user_values
            }),
        )
    }

    fn get_consumption_averages(
        &self,
        cuid: &str,
        start: Date,
        end: Date,
        language: &str,
    ) -> impl Future<Output = Result<ConsumptionAverageResult>> + Send {
        ready(self.take(
            "get_consumption_averages",
            vec![
                text(cuid),
                RecordedArgument::Date(start),
                RecordedArgument::Date(end),
                text(language),
            ],
            "ConsumptionAverageResult",
            |s| &mut s.consumption_averages,
        ))
    }

    fn get_monthly_consumption(
        &self,
        cuid: &str,
    ) -> impl Future<Output = Result<MonthlyConsumptionResult>> + Send {
        ready(self.take(
            "get_monthly_consumption",
            vec![text(cuid)],
            "MonthlyConsumptionResult",
            |s| &mut s.monthly_consumption,
        ))
    }

    fn get_consumption_values(
        &self,
        cuid: &str,
        year: i64,
        start: &str,
        end: &str,
    ) -> impl Future<Output = Result<ConsumptionValuesResult>> + Send {
        ready(self.take(
            "get_consumption_values",
            vec![
                text(cuid),
                RecordedArgument::Integer(year),
                text(start),
                text(end),
            ],
            "ConsumptionValuesResult",
            |s| &mut s.consumption_values,
        ))
    }

    fn get_profile(&self) -> impl Future<Output = Result<Profile>> + Send {
        ready(self.take("get_profile", vec![], "Profile", |s| &mut s.profiles))
    }

    fn get_settings(&self) -> impl Future<Output = Result<Settings>> + Send {
        ready(self.take("get_settings", vec![], "Settings", |s| &mut s.settings))
    }

    fn refresh_session(&self) -> impl Future<Output = Result<()>> + Send {
        ready(self.record("refresh_session", vec![]))
    }

    fn stats(&self) -> Stats {
        let mut state = self.state();
        state.recorded_calls.push(RecordedCall {
            method: "stats".to_owned(),
            arguments: vec![],
        });

        state.stats.clone()
    }

    fn reset_stats(&self) {
        let mut state = self.state();
        state.recorded_calls.push(RecordedCall {
            method: "reset_stats".to_owned(),
            arguments: vec![],
        });
        state.stats = Stats::default();
    }

    fn reset_session(&self) {
        let mut state = self.state();
        state.recorded_calls.push(RecordedCall {
            method: "reset_session".to_owned(),
            arguments: vec![],
        });
        state.stats.session_resets += 1;
    }
}
