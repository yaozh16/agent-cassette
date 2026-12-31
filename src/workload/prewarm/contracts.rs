use super::super::storage::Result;

pub(crate) trait TraceSource {
    type Step;
    fn take_steps(&mut self) -> Vec<Self::Step>;
}

pub(crate) struct PreparedStep<T> {
    pub delay_sec: f64,
    pub payload: T,
}

pub(crate) trait StepPreparer<S> {
    type Payload;
    fn prepare(&self, step: S) -> Result<PreparedStep<Self::Payload>>;
}

pub(super) trait PrewarmStrategy: Sized {
    type Payload;

    fn prepare<S: TraceSource>(
        sources: &mut [S],
        preparer: impl StepPreparer<S::Step, Payload = Self::Payload>,
    ) -> Result<Self>;

    async fn step(
        &self,
        trace: usize,
        index: usize,
    ) -> Result<Option<&PreparedStep<Self::Payload>>>;
}
