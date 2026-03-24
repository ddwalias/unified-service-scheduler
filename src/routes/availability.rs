use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    error::{AppError, ErrorEnvelope},
    models::api::{AvailabilityCheckRequest, AvailabilityCheckResponse},
    routes::validated_payload,
    services::availability::check_availability, state::AppState,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(check))
}

#[utoipa::path(
    post,
    path = "/availability/check",
    request_body = AvailabilityCheckRequest,
    responses(
        (status = 200, description = "Current availability snapshot for the requested window.", body = AvailabilityCheckResponse),
        (status = 400, description = "Malformed JSON or missing required fields.", body = ErrorEnvelope),
        (status = 404, description = "Requested dealership or service type was not found.", body = ErrorEnvelope),
        (status = 422, description = "Requested start time is invalid or the service type does not belong to the dealership.", body = ErrorEnvelope),
        (status = 500, description = "Unexpected internal server error.", body = ErrorEnvelope)
    ),
    tag = "availability"
)]
pub(crate) async fn check(
    State(state): State<AppState>,
    payload: Result<Json<AvailabilityCheckRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    let request = validated_payload(payload)?;

    let response = check_availability(&state.pool, request, chrono::Utc::now()).await?;
    Ok((StatusCode::OK, Json(response)))
}
