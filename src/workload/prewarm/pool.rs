use super::super::storage::Result;
use super::contracts::{PreparedStep, PrewarmStrategy, StepPreparer, TraceSource};
use super::full_trace::FullTracePrewarm;

pub(crate) struct TracePrewarmPool<T> {
    strategy: FullTracePrewarm<T>,
}

impl<T> TracePrewarmPool<T> {
    pub(crate) fn prepare<S: TraceSource>(
        sources: &mut [S],
        preparer: impl StepPreparer<S::Step, Payload = T>,
    ) -> Result<Self> {
        Ok(Self {
            strategy: FullTracePrewarm::prepare(sources, preparer)?,
        })
    }

    pub(crate) fn open(&self, trace: usize) -> TraceCursor<'_, T> {
        TraceCursor {
            pool: self,
            trace,
            index: 0,
        }
    }
}

pub(crate) struct TraceCursor<'a, T> {
    pool: &'a TracePrewarmPool<T>,
    trace: usize,
    index: usize,
}

impl<T> TraceCursor<'_, T> {
    pub(crate) async fn next(&mut self) -> Result<Option<(usize, &PreparedStep<T>)>> {
        let index = self.index;
        let step = self.pool.strategy.step(self.trace, index).await?;
        Ok(step.map(|step| {
            self.index += 1;
            (index, step)
        }))
    }
}
