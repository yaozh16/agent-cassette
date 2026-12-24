use super::super::storage::Result;
use super::contracts::{PreparedStep, PrewarmStrategy, StepPreparer, TraceSource};

pub(super) struct FullTracePrewarm<T> {
    traces: Vec<Vec<PreparedStep<T>>>,
}

impl<T> PrewarmStrategy for FullTracePrewarm<T> {
    type Payload = T;

    fn prepare<S: TraceSource>(
        sources: &mut [S],
        preparer: impl StepPreparer<S::Step, Payload = T>,
    ) -> Result<Self> {
        let traces = sources
            .iter_mut()
            .map(|source| {
                source
                    .take_steps()
                    .into_iter()
                    .map(|step| preparer.prepare(step))
                    .collect()
            })
            .collect::<Result<_>>()?;
        Ok(Self { traces })
    }

    async fn step(&self, trace: usize, index: usize) -> Result<Option<&PreparedStep<T>>> {
        Ok(self.traces[trace].get(index))
    }
}
