use std::net::SocketAddr;

use sqlx::postgres::PgPoolOptions;
use tracing::info;
use unified_service_scheduler_2::{
    app::build_app, config::Config, seed::seed_database, state::AppState,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env()?;
    init_tracing(&config.log_filter);

    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .connect(&config.database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    if config.seed_on_start {
        seed_database(&pool).await?;
    }

    let state = AppState { pool };
    let app = build_app(state);

    let address = SocketAddr::from((config.host, config.port));
    info!(%address, "starting unified service scheduler backend");

    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn init_tracing(log_filter: &str) {
    tracing_subscriber::fmt()
        .with_env_filter(log_filter)
        .with_target(false)
        .compact()
        .init();
}
