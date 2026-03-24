use axum::{Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::post};

use crate::{
    error::AppError, models::api::AvailabilityCheckRequest, routes::validated_payload,
    services::availability::check_availability, state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/availability/check", post(check))
}

async fn check(
    State(state): State<AppState>,
    payload: Result<Json<AvailabilityCheckRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    let request = validated_payload(payload)?;

    let decision = check_availability(&state.pool, request, chrono::Utc::now()).await?;
    Ok((StatusCode::OK, Json(decision.response)))
}
