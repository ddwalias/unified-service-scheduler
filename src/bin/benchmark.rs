use std::{
    env,
    error::Error,
    fmt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use chrono::{Duration as ChronoDuration, SecondsFormat, Utc};
use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{ContainerAsync, runners::AsyncRunner},
};
use tokio::{sync::Barrier, task::JoinHandle};
use tower::Service;
use unified_service_scheduler_2::{app::build_app, seed::seed_database, state::AppState};
use uuid::Uuid;

const BENCHMARK_CREATE_DEALERSHIP_ID: &str = "dealer_bench";
const BENCHMARK_CREATE_SERVICE_TYPE_ID: &str = "bench_oil_change";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let options = match BenchmarkOptions::parse(env::args().skip(1)) {
        Ok(options) => options,
        Err(error) if error.0.starts_with("usage:") => {
            println!("{error}");
            return Ok(());
        }
        Err(error) => return Err(Box::new(error) as Box<dyn Error>),
    };
    dotenvy::dotenv().ok();

    let database_max_connections = env::var("APP_DATABASE_MAX_CONNECTIONS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(10);

    let database_runtime =
        DatabaseRuntime::start(database_max_connections, options.seed_data).await?;
    database_runtime
        .prepare_benchmark_data(options.scenario, benchmark_parallelism(&options))
        .await?;
    println!(
        "benchmark setup: scenario={}, seeded={}, database={}, mode=in-process-router",
        options.scenario, options.seed_data, database_runtime.database_source
    );

    if options.concurrency_values.is_empty() || options.pool_sizes.is_empty() {
        let single_run_pool_size = options
            .pool_sizes
            .first()
            .copied()
            .unwrap_or(database_max_connections);
        let pool = if single_run_pool_size == database_max_connections {
            database_runtime.pool.clone()
        } else {
            database_runtime.connect_pool(single_run_pool_size).await?
        };
        let app = build_app(AppState { pool });
        run_single_benchmark(&options, app).await?;
    } else {
        run_sweep(&options, &database_runtime).await?;
    }

    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Scenario {
    Availability,
    Create,
    CreateHotspot,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self, UsageError> {
        match value {
            "availability" => Ok(Self::Availability),
            "create" => Ok(Self::Create),
            "create-hotspot" => Ok(Self::CreateHotspot),
            _ => Err(UsageError(format!(
                "unknown scenario '{value}', expected one of: availability, create, create-hotspot"
            ))),
        }
    }
}

impl fmt::Display for Scenario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Availability => write!(f, "availability"),
            Self::Create => write!(f, "create"),
            Self::CreateHotspot => write!(f, "create-hotspot"),
        }
    }
}

#[derive(Clone, Debug)]
struct BenchmarkOptions {
    scenario: Scenario,
    concurrency: usize,
    duration: Duration,
    warmup: Duration,
    seed_data: bool,
    concurrency_values: Vec<usize>,
    pool_sizes: Vec<u32>,
}

impl BenchmarkOptions {
    fn parse<I>(args: I) -> Result<Self, UsageError>
    where
        I: IntoIterator<Item = String>,
    {
        let mut scenario = Scenario::Availability;
        let mut concurrency = 32usize;
        let mut duration = Duration::from_secs(10);
        let mut warmup = Duration::from_secs(2);
        let mut seed_data = true;
        let mut concurrency_values = Vec::new();
        let mut pool_sizes = Vec::new();

        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--scenario" => {
                    let value = args
                        .next()
                        .ok_or_else(|| UsageError("missing value for --scenario".to_string()))?;
                    scenario = Scenario::parse(&value)?;
                }
                "--concurrency" => {
                    let value = args
                        .next()
                        .ok_or_else(|| UsageError("missing value for --concurrency".to_string()))?;
                    concurrency = parse_usize_flag("--concurrency", &value)?;
                }
                "--concurrency-values" => {
                    let value = args.next().ok_or_else(|| {
                        UsageError("missing value for --concurrency-values".to_string())
                    })?;
                    concurrency_values = parse_csv_usize_flag("--concurrency-values", &value)?;
                }
                "--duration-secs" => {
                    let value = args.next().ok_or_else(|| {
                        UsageError("missing value for --duration-secs".to_string())
                    })?;
                    duration = Duration::from_secs(parse_u64_flag("--duration-secs", &value)?);
                }
                "--warmup-secs" => {
                    let value = args
                        .next()
                        .ok_or_else(|| UsageError("missing value for --warmup-secs".to_string()))?;
                    warmup = Duration::from_secs(parse_u64_flag("--warmup-secs", &value)?);
                }
                "--no-seed" => {
                    seed_data = false;
                }
                "--pool-sizes" => {
                    let value = args
                        .next()
                        .ok_or_else(|| UsageError("missing value for --pool-sizes".to_string()))?;
                    pool_sizes = parse_csv_u32_flag("--pool-sizes", &value)?;
                }
                "--help" | "-h" => {
                    return Err(UsageError(Self::usage().to_string()));
                }
                _ => {
                    return Err(UsageError(format!(
                        "unknown argument '{arg}'\n\n{}",
                        Self::usage()
                    )));
                }
            }
        }

        if concurrency == 0 {
            return Err(UsageError(
                "--concurrency must be greater than 0".to_string(),
            ));
        }
        if duration.is_zero() {
            return Err(UsageError(
                "--duration-secs must be greater than 0".to_string(),
            ));
        }
        if concurrency_values.is_empty() ^ pool_sizes.is_empty() {
            return Err(UsageError(
                "--concurrency-values and --pool-sizes must be provided together".to_string(),
            ));
        }

        Ok(Self {
            scenario,
            concurrency,
            duration,
            warmup,
            seed_data,
            concurrency_values,
            pool_sizes,
        })
    }

    fn usage() -> &'static str {
        "usage: cargo run --bin benchmark -- [--scenario availability|create|create-hotspot] [--concurrency N] [--duration-secs N] [--warmup-secs N] [--concurrency-values 1,8,16,32] [--pool-sizes 8,16,32,64] [--no-seed]"
    }
}

#[derive(Debug)]
struct UsageError(String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for UsageError {}

#[derive(Debug, Default)]
struct WorkerStats {
    total_requests: u64,
    success_responses: u64,
    conflict_responses: u64,
    other_client_errors: u64,
    server_errors: u64,
    other_statuses: u64,
    latencies_micros: Vec<u32>,
}

impl WorkerStats {
    fn record(&mut self, status: StatusCode, latency: Duration) {
        self.total_requests += 1;
        self.latencies_micros.push(duration_to_micros(latency));

        if status.is_success() {
            self.success_responses += 1;
        } else if status == StatusCode::CONFLICT {
            self.conflict_responses += 1;
        } else if status.is_client_error() {
            self.other_client_errors += 1;
        } else if status.is_server_error() {
            self.server_errors += 1;
        } else {
            self.other_statuses += 1;
        }
    }

    fn merge(self, target: &mut BenchmarkReport) {
        target.total_requests += self.total_requests;
        target.success_responses += self.success_responses;
        target.conflict_responses += self.conflict_responses;
        target.other_client_errors += self.other_client_errors;
        target.server_errors += self.server_errors;
        target.other_statuses += self.other_statuses;
        target.latencies_micros.extend(self.latencies_micros);
    }
}

#[derive(Debug, Default)]
struct BenchmarkReport {
    elapsed: Duration,
    total_requests: u64,
    success_responses: u64,
    conflict_responses: u64,
    other_client_errors: u64,
    server_errors: u64,
    other_statuses: u64,
    latencies_micros: Vec<u32>,
}

#[derive(Clone)]
struct RunContext {
    scenario: Scenario,
    benchmark_id: Arc<str>,
    request_counter: Arc<AtomicU64>,
}

struct DatabaseRuntime {
    pool: sqlx::PgPool,
    database_url: String,
    database_source: &'static str,
    _container: Option<ContainerAsync<Postgres>>,
}

impl DatabaseRuntime {
    async fn start(max_connections: u32, seed_data: bool) -> Result<Self, Box<dyn Error>> {
        if let Ok(database_url) = env::var("DATABASE_URL") {
            let pool = connect_pool(&database_url, max_connections).await?;
            initialize_database(&pool, seed_data).await?;

            return Ok(Self {
                pool,
                database_url,
                database_source: "existing DATABASE_URL",
                _container: None,
            });
        }

        let container = Postgres::default()
            .with_db_name("unified_service_scheduler")
            .with_user("postgres")
            .with_password("postgres")
            .start()
            .await?;
        let host = container.get_host().await?;
        let port = container.get_host_port_ipv4(5432).await?;
        let database_url =
            format!("postgres://postgres:postgres@{host}:{port}/unified_service_scheduler");

        let pool = connect_pool(&database_url, max_connections).await?;
        initialize_database(&pool, seed_data).await?;

        Ok(Self {
            pool,
            database_url,
            database_source: "testcontainers postgres",
            _container: Some(container),
        })
    }

    async fn connect_pool(&self, max_connections: u32) -> Result<sqlx::PgPool, sqlx::Error> {
        connect_pool(&self.database_url, max_connections).await
    }

    async fn reset_database(&self, seed_data: bool) -> Result<(), Box<dyn Error>> {
        sqlx::query(
            r#"
            TRUNCATE appointments, vehicles, customers, technician_qualifications, technicians, service_bays, service_types, dealerships
            RESTART IDENTITY CASCADE
            "#,
        )
        .execute(&self.pool)
        .await?;

        if seed_data {
            seed_database(&self.pool).await?;
        }

        Ok(())
    }

    async fn prepare_benchmark_data(
        &self,
        scenario: Scenario,
        parallelism: usize,
    ) -> Result<(), Box<dyn Error>> {
        if matches!(scenario, Scenario::Create) {
            ensure_create_benchmark_capacity(&self.pool, parallelism).await?;
        }

        Ok(())
    }
}

#[derive(Debug)]
struct SweepResult {
    pool_size: u32,
    concurrency: usize,
    report: BenchmarkReport,
}

async fn run_phase(
    app: Router,
    options: &BenchmarkOptions,
    phase_duration: Duration,
) -> Result<BenchmarkReport, Box<dyn Error>> {
    let barrier = Arc::new(Barrier::new(options.concurrency + 1));
    let benchmark_id: Arc<str> = Arc::<str>::from(Uuid::new_v4().simple().to_string());
    let context = RunContext {
        scenario: options.scenario,
        benchmark_id,
        request_counter: Arc::new(AtomicU64::new(0)),
    };

    let mut handles: Vec<JoinHandle<Result<WorkerStats, UsageError>>> =
        Vec::with_capacity(options.concurrency);

    for _ in 0..options.concurrency {
        let barrier = barrier.clone();
        let app = app.clone();
        let context = context.clone();

        handles.push(tokio::spawn(async move {
            worker_loop(app, barrier, context, phase_duration).await
        }));
    }

    let started_at = Instant::now();
    barrier.wait().await;

    let mut report = BenchmarkReport::default();

    for handle in handles {
        let stats = handle.await??;
        stats.merge(&mut report);
    }

    report.elapsed = started_at.elapsed();
    Ok(report)
}

async fn run_single_benchmark(
    options: &BenchmarkOptions,
    app: Router,
) -> Result<(), Box<dyn Error>> {
    println!(
        "single run: concurrency={}, pool_size={}, warmup={}s, duration={}s",
        options.concurrency,
        options
            .pool_sizes
            .first()
            .copied()
            .unwrap_or_else(default_pool_size),
        options.warmup.as_secs(),
        options.duration.as_secs()
    );

    if !options.warmup.is_zero() {
        let warmup = run_phase(app.clone(), options, options.warmup).await?;
        println!(
            "warmup complete: total_requests={}, elapsed={:.2}s, rps={:.2}",
            warmup.total_requests,
            warmup.elapsed.as_secs_f64(),
            warmup.total_requests as f64 / warmup.elapsed.as_secs_f64()
        );
    }

    let report = run_phase(app, options, options.duration).await?;
    print_report(options, report);
    Ok(())
}

async fn run_sweep(
    options: &BenchmarkOptions,
    database_runtime: &DatabaseRuntime,
) -> Result<(), Box<dyn Error>> {
    let mut results = Vec::new();

    for &pool_size in &options.pool_sizes {
        for &concurrency in &options.concurrency_values {
            if matches!(options.scenario, Scenario::Create | Scenario::CreateHotspot) {
                database_runtime.reset_database(options.seed_data).await?;
                database_runtime
                    .prepare_benchmark_data(options.scenario, benchmark_parallelism(options))
                    .await?;
            }

            let pool = database_runtime.connect_pool(pool_size).await?;
            let app = build_app(AppState { pool: pool.clone() });
            let sweep_options = BenchmarkOptions {
                scenario: options.scenario,
                concurrency,
                duration: options.duration,
                warmup: options.warmup,
                seed_data: options.seed_data,
                concurrency_values: Vec::new(),
                pool_sizes: vec![pool_size],
            };

            if !sweep_options.warmup.is_zero() {
                let _warmup = run_phase(app.clone(), &sweep_options, sweep_options.warmup).await?;
            }

            let report = run_phase(app, &sweep_options, sweep_options.duration).await?;
            results.push(SweepResult {
                pool_size,
                concurrency,
                report,
            });

            pool.close().await;
        }
    }

    print_sweep_results(options, &results);
    Ok(())
}

async fn worker_loop(
    app: Router,
    barrier: Arc<Barrier>,
    context: RunContext,
    phase_duration: Duration,
) -> Result<WorkerStats, UsageError> {
    barrier.wait().await;
    let benchmark_started = Instant::now();
    let deadline = benchmark_started + phase_duration;
    let mut app = app;

    let mut stats = WorkerStats::default();

    while Instant::now() < deadline {
        let request_number = context.request_counter.fetch_add(1, Ordering::Relaxed);
        let request = build_request(&context, request_number)?;
        let request_started = Instant::now();
        let status = Service::call(&mut app, request)
            .await
            .map_err(|error| UsageError(format!("request failed: {error}")))?
            .status();

        stats.record(status, request_started.elapsed());
    }

    Ok(stats)
}

fn build_request(context: &RunContext, request_number: u64) -> Result<Request<Body>, UsageError> {
    match context.scenario {
        Scenario::Availability => {
            let body = r#"{"dealership_id":"dealer_001","service_type_id":"full_service","requested_start_at":"2099-01-15T12:00:00Z"}"#;
            json_request("/api/v1/availability/check", body)
        }
        Scenario::Create => {
            let requested_start_at = (Utc::now()
                + ChronoDuration::days(3650)
                + ChronoDuration::minutes((request_number as i64) * 61))
            .to_rfc3339_opts(SecondsFormat::Secs, true);

            let body = format!(
                r#"{{"dealership_id":"{dealership_id}","service_type_id":"{service_type_id}","requested_start_at":"{requested_start_at}","customer":{{"first_name":"Bench","last_name":"Run","email":"bench+{benchmark_id}-{request_number}@example.com","phone":"+6500000000"}},"vehicle":{{"vin":"{vin}","registration_number":"BENCH-{request_number}","make":"Toyota","model":"Corolla"}}}}"#,
                dealership_id = BENCHMARK_CREATE_DEALERSHIP_ID,
                service_type_id = BENCHMARK_CREATE_SERVICE_TYPE_ID,
                benchmark_id = context.benchmark_id,
                vin = make_vin(request_number),
            );
            json_request("/api/v1/appointments", &body)
        }
        Scenario::CreateHotspot => {
            let body = format!(
                r#"{{"dealership_id":"dealer_001","service_type_id":"full_service","requested_start_at":"2099-01-15T12:00:00Z","customer":{{"first_name":"Hot","last_name":"Spot","email":"hotspot+{benchmark_id}-{request_number}@example.com","phone":"+6511111111"}},"vehicle":{{"vin":"{vin}","registration_number":"HOT-{request_number}","make":"Honda","model":"Civic"}}}}"#,
                benchmark_id = context.benchmark_id,
                vin = make_vin(request_number),
            );
            json_request("/api/v1/appointments", &body)
        }
    }
}

fn json_request(path: &str, body: &str) -> Result<Request<Body>, UsageError> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .map_err(|error| UsageError(format!("failed to build request: {error}")))
}

fn make_vin(request_number: u64) -> String {
    format!("BENCH{:012}", request_number % 1_000_000_000_000)
}

fn duration_to_micros(duration: Duration) -> u32 {
    u32::try_from(duration.as_micros()).unwrap_or(u32::MAX)
}

fn print_report(options: &BenchmarkOptions, mut report: BenchmarkReport) {
    report.latencies_micros.sort_unstable();

    let elapsed = report.elapsed.as_secs_f64();
    let total_rps = report.total_requests as f64 / elapsed;
    let success_rps = report.success_responses as f64 / elapsed;
    let avg_latency = if report.latencies_micros.is_empty() {
        0.0
    } else {
        let total: u128 = report
            .latencies_micros
            .iter()
            .map(|value| u128::from(*value))
            .sum();
        total as f64 / report.latencies_micros.len() as f64 / 1_000.0
    };

    println!();
    println!("benchmark results");
    println!("scenario: {}", options.scenario);
    println!("elapsed_seconds: {:.2}", elapsed);
    println!("total_requests: {}", report.total_requests);
    println!("throughput_rps: {:.2}", total_rps);
    println!("successful_rps: {:.2}", success_rps);
    println!("success_responses: {}", report.success_responses);
    println!("conflict_responses: {}", report.conflict_responses);
    println!("other_client_errors: {}", report.other_client_errors);
    println!("server_errors: {}", report.server_errors);
    println!("other_statuses: {}", report.other_statuses);
    println!("latency_avg_ms: {:.2}", avg_latency);
    println!(
        "latency_p50_ms: {:.2}",
        percentile_latency_ms(&report.latencies_micros, 0.50)
    );
    println!(
        "latency_p95_ms: {:.2}",
        percentile_latency_ms(&report.latencies_micros, 0.95)
    );
    println!(
        "latency_p99_ms: {:.2}",
        percentile_latency_ms(&report.latencies_micros, 0.99)
    );
    println!(
        "latency_max_ms: {:.2}",
        report
            .latencies_micros
            .last()
            .map(|value| f64::from(*value) / 1_000.0)
            .unwrap_or(0.0)
    );
    println!();
    println!(
        "note: this benchmark drives the Axum router in-process, so it measures application + database throughput without TCP/network overhead."
    );
}

fn print_sweep_results(options: &BenchmarkOptions, results: &[SweepResult]) {
    println!();
    println!("sweep results");
    println!("scenario: {}", options.scenario);
    println!("duration_seconds: {}", options.duration.as_secs());
    println!("warmup_seconds: {}", options.warmup.as_secs());
    println!();
    println!(
        "{:>10} {:>12} {:>14} {:>14} {:>14} {:>14}",
        "pool", "concurrency", "throughput_rps", "success_rps", "p95_ms", "p99_ms"
    );

    for result in results {
        println!(
            "{:>10} {:>12} {:>14.2} {:>14.2} {:>14.2} {:>14.2}",
            result.pool_size,
            result.concurrency,
            result.report.total_requests as f64 / result.report.elapsed.as_secs_f64(),
            result.report.success_responses as f64 / result.report.elapsed.as_secs_f64(),
            percentile_latency_ms(&sorted_latencies(&result.report), 0.95),
            percentile_latency_ms(&sorted_latencies(&result.report), 0.99),
        );
    }

    if let Some(best) = results.iter().max_by(|left, right| {
        let left_rps = left.report.total_requests as f64 / left.report.elapsed.as_secs_f64();
        let right_rps = right.report.total_requests as f64 / right.report.elapsed.as_secs_f64();
        left_rps
            .partial_cmp(&right_rps)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        println!();
        println!(
            "best: pool={}, concurrency={}, throughput_rps={:.2}, p95_ms={:.2}",
            best.pool_size,
            best.concurrency,
            best.report.total_requests as f64 / best.report.elapsed.as_secs_f64(),
            percentile_latency_ms(&sorted_latencies(&best.report), 0.95),
        );
    }

    println!();
    println!(
        "note: this benchmark drives the Axum router in-process, so it measures application + database throughput without TCP/network overhead."
    );
}

fn percentile_latency_ms(latencies_micros: &[u32], percentile: f64) -> f64 {
    if latencies_micros.is_empty() {
        return 0.0;
    }

    let last_index = latencies_micros.len() - 1;
    let index = (last_index as f64 * percentile).round() as usize;
    f64::from(latencies_micros[index]) / 1_000.0
}

fn parse_usize_flag(flag: &str, value: &str) -> Result<usize, UsageError> {
    value
        .parse()
        .map_err(|_| UsageError(format!("{flag} must be a positive integer")))
}

fn parse_u64_flag(flag: &str, value: &str) -> Result<u64, UsageError> {
    value
        .parse()
        .map_err(|_| UsageError(format!("{flag} must be a positive integer")))
}

fn parse_csv_usize_flag(flag: &str, value: &str) -> Result<Vec<usize>, UsageError> {
    let values = value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| parse_usize_flag(flag, value))
        .collect::<Result<Vec<_>, _>>()?;

    if values.is_empty() {
        return Err(UsageError(format!(
            "{flag} must contain at least one value"
        )));
    }

    Ok(values)
}

fn parse_csv_u32_flag(flag: &str, value: &str) -> Result<Vec<u32>, UsageError> {
    let values = value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .parse()
                .map_err(|_| UsageError(format!("{flag} must contain positive integers")))
        })
        .collect::<Result<Vec<_>, _>>()?;

    if values.is_empty() {
        return Err(UsageError(format!(
            "{flag} must contain at least one value"
        )));
    }

    Ok(values)
}

fn default_pool_size() -> u32 {
    env::var("APP_DATABASE_MAX_CONNECTIONS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(10)
}

fn benchmark_parallelism(options: &BenchmarkOptions) -> usize {
    let sweep_peak = options
        .concurrency_values
        .iter()
        .copied()
        .max()
        .unwrap_or(0);

    options.concurrency.max(sweep_peak).max(1)
}

fn sorted_latencies(report: &BenchmarkReport) -> Vec<u32> {
    let mut latencies = report.latencies_micros.clone();
    latencies.sort_unstable();
    latencies
}

async fn connect_pool(
    database_url: &str,
    max_connections: u32,
) -> Result<sqlx::PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .connect(database_url)
        .await
}

async fn initialize_database(pool: &sqlx::PgPool, seed_data: bool) -> Result<(), Box<dyn Error>> {
    sqlx::migrate!("./migrations").run(pool).await?;
    if seed_data {
        seed_database(pool).await?;
    }

    Ok(())
}

async fn ensure_create_benchmark_capacity(
    pool: &sqlx::PgPool,
    parallelism: usize,
) -> Result<(), sqlx::Error> {
    let resource_count = parallelism.max(16);

    sqlx::query(
        r#"
        INSERT INTO dealerships (id, name, timezone, is_active)
        VALUES ($1, 'Benchmark Create Dealership', 'UTC', TRUE)
        ON CONFLICT (id) DO UPDATE
        SET name = EXCLUDED.name,
            timezone = EXCLUDED.timezone,
            is_active = EXCLUDED.is_active
        "#,
    )
    .bind(BENCHMARK_CREATE_DEALERSHIP_ID)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO service_types (id, dealership_id, name, duration_minutes, is_active)
        VALUES ($1, $2, 'Benchmark Oil Change', 60, TRUE)
        ON CONFLICT (id) DO UPDATE
        SET dealership_id = EXCLUDED.dealership_id,
            name = EXCLUDED.name,
            duration_minutes = EXCLUDED.duration_minutes,
            is_active = EXCLUDED.is_active
        "#,
    )
    .bind(BENCHMARK_CREATE_SERVICE_TYPE_ID)
    .bind(BENCHMARK_CREATE_DEALERSHIP_ID)
    .execute(pool)
    .await?;

    for index in 0..resource_count {
        let technician_id = format!("bench_tech_{index:04}");
        let technician_name = format!("Benchmark Technician {index:04}");
        let bay_id = format!("bench_bay_{index:04}");
        let bay_name = format!("Benchmark Bay {index:04}");

        sqlx::query(
            r#"
            INSERT INTO technicians (id, dealership_id, name, is_active)
            VALUES ($1, $2, $3, TRUE)
            ON CONFLICT (id) DO UPDATE
            SET dealership_id = EXCLUDED.dealership_id,
                name = EXCLUDED.name,
                is_active = EXCLUDED.is_active
            "#,
        )
        .bind(&technician_id)
        .bind(BENCHMARK_CREATE_DEALERSHIP_ID)
        .bind(&technician_name)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO technician_qualifications (technician_id, service_type_id)
            VALUES ($1, $2)
            ON CONFLICT (technician_id, service_type_id) DO NOTHING
            "#,
        )
        .bind(&technician_id)
        .bind(BENCHMARK_CREATE_SERVICE_TYPE_ID)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO service_bays (id, dealership_id, name, is_active)
            VALUES ($1, $2, $3, TRUE)
            ON CONFLICT (id) DO UPDATE
            SET dealership_id = EXCLUDED.dealership_id,
                name = EXCLUDED.name,
                is_active = EXCLUDED.is_active
            "#,
        )
        .bind(&bay_id)
        .bind(BENCHMARK_CREATE_DEALERSHIP_ID)
        .bind(&bay_name)
        .execute(pool)
        .await?;
    }

    Ok(())
}
