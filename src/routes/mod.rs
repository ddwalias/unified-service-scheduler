mod appointments;
mod availability;

use axum::{Json, Router, extract::rejection::JsonRejection};

use crate::{error::AppError, models::api::Validate, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(availability::router())
        .merge(appointments::router())
}

fn validated_payload<T: Validate>(payload: Result<Json<T>, JsonRejection>) -> Result<T, AppError> {
    let Json(mut request) = payload.map_err(AppError::from)?;
    request.validate()?;
    Ok(request)
}
