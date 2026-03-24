pub mod appointments;
pub mod availability;

use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use axum::{Json, extract::rejection::JsonRejection};

use crate::{docs::ApiDoc, error::AppError, models::api::Validate, state::AppState};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest(
            "/api/v1",
            OpenApiRouter::new()
                .merge(availability::router())
                .merge(appointments::router()),
        )
}

fn validated_payload<T: Validate>(payload: Result<Json<T>, JsonRejection>) -> Result<T, AppError> {
    let Json(mut request) = payload.map_err(AppError::from)?;
    request.validate()?;
    Ok(request)
}
