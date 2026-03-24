use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use tracing::instrument;

use crate::{
    domain::calculate_end_at,
    error::AppError,
    models::api::{AvailabilityCheckRequest, AvailabilityCheckResponse},
    repositories,
};

#[derive(Debug)]
pub struct ReservedAvailability {
    pub technician_id: String,
    pub service_bay_id: String,
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
}

#[instrument(skip(pool))]
pub async fn check_availability(
    pool: &PgPool,
    request: AvailabilityCheckRequest,
    now: DateTime<Utc>,
) -> Result<AvailabilityCheckResponse, AppError> {
    let mut connection = pool.acquire().await.map_err(AppError::from)?;
    let end_at = validate_request_window(
        &mut connection,
        &request.dealership_id,
        &request.service_type_id,
        request.requested_start_at,
        now,
    )
    .await?;
    let available_resources = repositories::find_available_resources_observe(
        &mut connection,
        &request.dealership_id,
        &request.service_type_id,
        request.requested_start_at,
        end_at,
    )
    .await
    .map_err(AppError::from)?;

    Ok(build_availability_response(
        request,
        end_at,
        available_resources.technician_ids,
        available_resources.service_bay_ids,
    ))
}

#[instrument(skip(connection))]
pub async fn reserve_availability(
    connection: &mut PgConnection,
    dealership_id: &str,
    service_type_id: &str,
    requested_start_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<ReservedAvailability, AppError> {
    let end_at = validate_request_window(
        connection,
        dealership_id,
        service_type_id,
        requested_start_at,
        now,
    )
    .await?;
    let technician_id = repositories::reserve_available_technician_id(
        &mut *connection,
        dealership_id,
        service_type_id,
        requested_start_at,
        end_at,
    )
    .await?
    .ok_or_else(AppError::no_technician_available)?;
    let service_bay_id = repositories::reserve_available_service_bay_id(
        &mut *connection,
        dealership_id,
        requested_start_at,
        end_at,
    )
    .await?
    .ok_or_else(AppError::no_service_bay_available)?;

    Ok(ReservedAvailability {
        technician_id,
        service_bay_id,
        start_at: requested_start_at,
        end_at,
    })
}

async fn validate_request_window(
    connection: &mut PgConnection,
    dealership_id: &str,
    service_type_id: &str,
    requested_start_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, AppError> {
    if requested_start_at <= now {
        return Err(AppError::invalid_start_time());
    }

    let service_type_validation = repositories::validate_bookable_service_type(
        &mut *connection,
        dealership_id,
        service_type_id,
    )
    .await
    .map_err(AppError::from)?;

    if !service_type_validation.active_dealership_exists {
        return Err(AppError::dealership_not_found());
    }

    if !service_type_validation.active_service_type_exists {
        return Err(AppError::service_type_not_found());
    }

    if !service_type_validation.service_type_belongs_to_dealership {
        return Err(AppError::service_type_invalid_for_dealership());
    }

    let end_at = calculate_end_at(
        requested_start_at,
        service_type_validation
            .duration_minutes
            .ok_or_else(AppError::service_type_not_found)?,
    )?;
    Ok(end_at)
}

fn build_availability_response(
    request: AvailabilityCheckRequest,
    end_at: DateTime<Utc>,
    technician_ids: Vec<String>,
    service_bay_ids: Vec<String>,
) -> AvailabilityCheckResponse {
    let reason = if technician_ids.is_empty() {
        Some("NO_TECHNICIAN_AVAILABLE")
    } else if service_bay_ids.is_empty() {
        Some("NO_SERVICE_BAY_AVAILABLE")
    } else {
        None
    };

    AvailabilityCheckResponse {
        available: reason.is_none(),
        dealership_id: request.dealership_id,
        service_type_id: request.service_type_id,
        start_at: request.requested_start_at,
        end_at,
        technician_ids,
        service_bay_ids,
        reason,
    }
}
