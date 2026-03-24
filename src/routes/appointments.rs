use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};

use crate::{
    error::AppError,
    models::api::CreateAppointmentRequest,
    routes::validated_payload,
    services::appointments::{create_appointment, get_appointment},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/appointments", post(create))
        .route("/appointments/{appointment_id}", get(show))
}

async fn create(
    State(state): State<AppState>,
    payload: Result<Json<CreateAppointmentRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    let request = validated_payload(payload)?;

    let response = create_appointment(&state.pool, &request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

async fn show(
    State(state): State<AppState>,
    Path(appointment_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let response = get_appointment(&state.pool, &appointment_id).await?;
    Ok((StatusCode::OK, Json(response)))
}
