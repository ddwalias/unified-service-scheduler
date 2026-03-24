use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    error::{AppError, ErrorEnvelope},
    models::api::{AppointmentResponse, CreateAppointmentRequest},
    routes::validated_payload,
    services::appointments::{create_appointment, get_appointment},
    state::AppState,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(create, show))
}

#[utoipa::path(
    post,
    path = "/appointments",
    request_body = CreateAppointmentRequest,
    responses(
        (status = 201, description = "Appointment created successfully.", body = AppointmentResponse),
        (status = 400, description = "Malformed JSON or missing required fields.", body = ErrorEnvelope),
        (status = 404, description = "Requested dealership, service type, or appointment was not found.", body = ErrorEnvelope),
        (status = 409, description = "The requested slot could not be booked.", body = ErrorEnvelope),
        (status = 422, description = "Requested start time is invalid or the service type does not belong to the dealership.", body = ErrorEnvelope),
        (status = 500, description = "Unexpected internal server error.", body = ErrorEnvelope)
    ),
    tag = "appointments"
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    payload: Result<Json<CreateAppointmentRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    let request = validated_payload(payload)?;

    let response = create_appointment(&state.pool, &request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

#[utoipa::path(
    get,
    path = "/appointments/{appointment_id}",
    params(
        ("appointment_id" = String, Path, description = "Appointment identifier")
    ),
    responses(
        (status = 200, description = "Appointment details.", body = AppointmentResponse),
        (status = 404, description = "Requested appointment was not found.", body = ErrorEnvelope),
        (status = 500, description = "Unexpected internal server error.", body = ErrorEnvelope)
    ),
    tag = "appointments"
)]
pub(crate) async fn show(
    State(state): State<AppState>,
    Path(appointment_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let response = get_appointment(&state.pool, &appointment_id).await?;
    Ok((StatusCode::OK, Json(response)))
}
