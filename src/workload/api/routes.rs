//! The Web BFF and experiment clients share the same workload endpoints.
use super::{
    super::storage::{read, Cleanup, Result, Store},
    super::{
        dataset::{Dataset, WorkloadProfile},
        job::contracts::{JobRequest, JobTemplate, Preview},
        job::{lifecycle::LifecycleJob, Plan, Queue},
    },
};
use crate::common::helpers::error::Error;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};

struct Workloads {
    catalog: Arc<Store>,
    queue: Queue,
}
type App = State<Arc<Workloads>>;
type Reply = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;
fn reply(result: Result<Value>) -> Reply {
    result.map(Json).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
    })
}

pub(crate) async fn routes(
    sink: Arc<dyn crate::common::telemetry::sink::TelemetrySink>,
    root: PathBuf,
) -> crate::common::helpers::error::Result<Router> {
    let store = Store::open(root).map_err(|e| Error::Internal(e.to_string()))?;
    let catalog = Arc::new(store);
    let queue = Queue::open(catalog.jobs.clone(), sink)
        .await
        .map_err(|e| Error::Internal(e.to_string()))?;
    let api = Router::new()
        .route("/datasets/inspect", post(inspect))
        .route("/datasets", get(datasets).post(register))
        .route("/datasets/{name}/traces", get(traces))
        .route("/profiles", get(profiles).post(profile))
        .route("/profiles/{name}", get(get_profile).put(put_profile))
        .route("/templates", get(templates).post(template))
        .route("/templates/{name}", get(get_template).put(put_template))
        .route("/jobs/preview", post(preview))
        .route("/jobs", get(jobs).post(submit).delete(clear_jobs))
        .route("/jobs/{id}", get(status).delete(delete_job))
        .route("/jobs/{id}/cancel", post(cancel))
        .route("/jobs/{id}/release", post(release))
        .route("/jobs/{id}/finish", post(finish))
        .route("/jobs/{id}/tasks", get(tasks))
        .route("/jobs/{id}/metrics", get(metrics))
        .route("/jobs/{id}/report", get(report))
        .with_state(Arc::new(Workloads { catalog, queue }));
    Ok(Router::new().nest("/internal/workloads", api))
}

async fn inspect(Json(input): Json<Value>) -> Reply {
    reply(Dataset::parse(input).and_then(|d| d.inspect()))
}
async fn register(State(q): App, Json(input): Json<Value>) -> Reply {
    reply(Dataset::parse(input).and_then(|d| d.register(&q.catalog)))
}
async fn datasets(State(q): App) -> Reply {
    reply(q.catalog.list("datasets").map(Value::Array))
}
async fn traces(State(q): App, Path(name): Path<String>) -> Reply {
    reply(read::<Dataset>(q.catalog.path("datasets", &name)).and_then(|d| Ok(json!(d.load(None)?))))
}
async fn profiles(State(q): App) -> Reply {
    reply(q.catalog.list("profiles").map(Value::Array))
}
async fn profile(State(q): App, Json(input): Json<Value>) -> Reply {
    reply((|| {
        let pool = WorkloadProfile::parse(input)?;
        let _: Dataset = read(q.catalog.path("datasets", &pool.dataset))?;
        q.catalog.put("profiles", &pool.name, &pool)?;
        Ok(json!(pool))
    })())
}

async fn get_profile(State(q): App, Path(name): Path<String>) -> Reply {
    reply(read(q.catalog.path("profiles", &name)))
}
async fn put_profile(state: App, Path(name): Path<String>, Json(mut input): Json<Value>) -> Reply {
    input["name"] = json!(name);
    profile(state, Json(input)).await
}
async fn templates(State(q): App) -> Reply {
    reply(q.catalog.list("templates").map(Value::Array))
}
async fn get_template(State(q): App, Path(name): Path<String>) -> Reply {
    reply(read(q.catalog.path("templates", &name)))
}
async fn put_template(
    state: App,
    Path(name): Path<String>,
    Json(mut t): Json<JobTemplate>,
) -> Reply {
    t.name = name;
    template(state, Json(t)).await
}
async fn template(State(q): App, Json(t): Json<JobTemplate>) -> Reply {
    reply(q.catalog.put("templates", &t.name, &t).map(|_| json!(t)))
}
async fn preview(State(q): App, Json(input): Json<Preview>) -> Reply {
    let plan = match input {
        Preview::Registered(request) => request.plan(&q.catalog),
        Preview::Draft(job) => Plan::build(job),
    };
    reply(plan.map(|plan| plan.preview()))
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Submission {
    Replay(JobRequest),
    Lifecycle(LifecycleJob),
}
async fn submit(State(q): App, Json(r): Json<Submission>) -> Reply {
    reply(match r {
        Submission::Replay(request) => request
            .plan(&q.catalog)
            .and_then(|plan| q.queue.submit(plan)),
        Submission::Lifecycle(job) => q.queue.lifecycle(job),
    })
}
async fn release(State(q): App, Path(id): Path<u64>) -> Reply {
    reply(q.queue.release(id))
}
#[derive(Deserialize)]
struct JobPage {
    after: Option<u64>,
    limit: Option<usize>,
}
async fn jobs(State(q): App, Query(page): Query<JobPage>) -> Reply {
    reply(
        q.queue
            .jobs(page.after.unwrap_or(0), page.limit.unwrap_or(100))
            .map(Value::Array),
    )
}

#[derive(Deserialize)]
struct History {
    before: Option<u64>,
    keep: Option<u64>,
}
async fn clear_jobs(State(q): App, Query(history): Query<History>) -> Reply {
    let selection = Cleanup::History {
        before: history.before,
        keep: history.keep,
    };
    delete(q, selection).await
}
async fn delete_job(State(q): App, Path(id): Path<u64>) -> Reply {
    delete(q, Cleanup::Job(id)).await
}
async fn delete(q: Arc<Workloads>, selection: Cleanup) -> Reply {
    // Large observation directories can take time to remove.
    let jobs = q.catalog.jobs.clone();
    let result = tokio::task::spawn_blocking(move || jobs.delete(selection)).await;
    reply(
        result
            .map_err(Into::into)
            .and_then(|r| r.map(|deleted| json!({"deleted":deleted}))),
    )
}
async fn status(State(q): App, Path(id): Path<u64>) -> Reply {
    reply(q.queue.get(id))
}
async fn cancel(State(q): App, Path(id): Path<u64>) -> Reply {
    reply(q.queue.signal(id, false, None))
}
#[derive(Deserialize)]
struct Page {
    offset: Option<usize>,
    limit: Option<usize>,
    end: Option<u64>,
}
async fn finish(State(q): App, Path(id): Path<u64>, Query(page): Query<Page>) -> Reply {
    reply(q.queue.signal(id, true, page.end))
}
async fn tasks(State(q): App, Path(id): Path<u64>, Query(page): Query<Page>) -> Reply {
    reply(
        q.catalog
            .jobs
            .records(
                id,
                "tasks/results.jsonl",
                page.offset.unwrap_or(0),
                page.limit.unwrap_or(100),
            )
            .map(Value::Array),
    )
}
async fn metrics(State(q): App, Path(id): Path<u64>, Query(page): Query<Page>) -> Reply {
    reply(
        q.catalog
            .jobs
            .records(
                id,
                "observation/metrics.jsonl",
                page.offset.unwrap_or(0),
                page.limit.unwrap_or(1000),
            )
            .and_then(|points| Ok(json!({"points":points,"window":q.queue.window(id)?}))),
    )
}
async fn report(State(q): App, Path(id): Path<u64>) -> Reply {
    reply(read(q.catalog.jobs.directory(id).join("report.json")))
}
