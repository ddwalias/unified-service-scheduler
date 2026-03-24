use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use tracing::error;
use utoipa::ToSchema;

#[derive(Debug)]
pub enum AppError {
    Validation {
        code: &'static str,
        message: String,
        status: StatusCode,
    },
    NotFound {
        code: &'static str,
        message: String,
    },
    Conflict {
        code: &'static str,
        message: String,
    },
    Internal(String),
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorEnvelope {
    pub error: ErrorPayload,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorPayload {
    #[schema(example = "VALIDATION_ERROR")]
    pub code: String,
    #[schema(example = "The request body is malformed or missing required fields.")]
    pub message: String,
}

impl AppError {
    pub fn malformed_json() -> Self {
        Self::validation(
            "VALIDATION_ERROR",
            "The request body is malformed or missing required fields.",
            StatusCode::BAD_REQUEST,
        )
    }

    pub fn validation(code: &'static str, message: impl Into<String>, status: StatusCode) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            status,
        }
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::NotFound {
            code,
            message: message.into(),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    pub fn invalid_start_time() -> Self {
        Self::validation(
            "INVALID_START_TIME",
            "Requested start time must be in the future.",
            StatusCode::UNPROCESSABLE_ENTITY,
        )
    }

    pub fn dealership_not_found() -> Self {
        Self::not_found(
            "DEALERSHIP_NOT_FOUND",
            "The requested dealership does not exist.",
        )
    }

    pub fn service_type_not_found() -> Self {
        Self::not_found(
            "SERVICE_TYPE_NOT_FOUND",
            "The requested service type does not exist.",
        )
    }

    pub fn service_type_invalid_for_dealership() -> Self {
        Self::validation(
            "SERVICE_TYPE_INVALID_FOR_DEALERSHIP",
            "The requested service type does not belong to the selected dealership.",
            StatusCode::UNPROCESSABLE_ENTITY,
        )
    }

    pub fn no_technician_available() -> Self {
        Self::conflict(
            "NO_TECHNICIAN_AVAILABLE",
            "No qualified technician is available for the requested time window.",
        )
    }

    pub fn no_service_bay_available() -> Self {
        Self::conflict(
            "NO_SERVICE_BAY_AVAILABLE",
            "No service bay is available for the requested time window.",
        )
    }

    pub fn booking_conflict() -> Self {
        Self::conflict(
            "BOOKING_CONFLICT",
            "The requested slot became unavailable during booking.",
        )
    }

    pub fn appointment_not_found() -> Self {
        Self::not_found(
            "APPOINTMENT_NOT_FOUND",
            "The requested appointment does not exist.",
        )
    }
}

impl From<sqlx::Error> for AppError {
    fn from(value: sqlx::Error) -> Self {
        Self::internal(value.to_string())
    }
}

impl From<JsonRejection> for AppError {
    fn from(_: JsonRejection) -> Self {
        Self::malformed_json()
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Validation {
                code,
                message,
                status,
            } => (status, code, message),
            Self::NotFound { code, message } => (StatusCode::NOT_FOUND, code, message),
            Self::Conflict { code, message } => (StatusCode::CONFLICT, code, message),
            Self::Internal(message) => {
                error!(detail = %message, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "An unexpected internal error occurred.".to_string(),
                )
            }
        };

        (
            status,
            Json(ErrorEnvelope {
                error: ErrorPayload {
                    code: code.to_string(),
                    message,
                },
            }),
        )
            .into_response()
    }
}
