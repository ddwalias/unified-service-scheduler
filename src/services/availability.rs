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
pub struct AvailabilityDecision {
    pub response: AvailabilityCheckResponse,
}

#[derive(Debug)]
pub struct SelectedResources<'a> {
    pub technician_id: &'a str,
    pub service_bay_id: &'a str,
}

impl AvailabilityDecision {
    pub fn selected_resources(&self) -> Result<SelectedResources<'_>, AppError> {
        let technician_id = self
            .response
            .technician_ids
            .first()
            .map(String::as_str)
            .ok_or_else(AppError::no_technician_available)?;
        let service_bay_id = self
            .response
            .service_bay_ids
            .first()
            .map(String::as_str)
            .ok_or_else(AppError::no_service_bay_available)?;

        Ok(SelectedResources {
            technician_id,
            service_bay_id,
        })
    }
}

#[instrument(skip(pool))]
pub async fn check_availability(
    pool: &PgPool,
    request: AvailabilityCheckRequest,
    now: DateTime<Utc>,
) -> Result<AvailabilityDecision, AppError> {
    let mut connection = pool.acquire().await.map_err(AppError::from)?;
    let end_at = validate_request_window(&mut connection, &request, now).await?;
    let available_resources = repositories::find_available_resources_observe(
        &mut connection,
        &request.dealership_id,
        &request.service_type_id,
        request.requested_start_at,
        end_at,
    )
    .await
    .map_err(AppError::from)?;

    Ok(build_decision(
        request,
        end_at,
        available_resources.technician_ids,
        available_resources.service_bay_ids,
    ))
}

#[instrument(skip(connection))]
pub async fn reserve_availability(
    connection: &mut PgConnection,
    request: AvailabilityCheckRequest,
    now: DateTime<Utc>,
) -> Result<AvailabilityDecision, AppError> {
    let end_at = validate_request_window(connection, &request, now).await?;
    let technician_id = repositories::reserve_available_technician_id(
        &mut *connection,
        &request.dealership_id,
        &request.service_type_id,
        request.requested_start_at,
        end_at,
    )
    .await?;
    let service_bay_id = repositories::reserve_available_service_bay_id(
        &mut *connection,
        &request.dealership_id,
        request.requested_start_at,
        end_at,
    )
    .await?;

    Ok(build_decision(
        request,
        end_at,
        technician_id.into_iter().collect(),
        service_bay_id.into_iter().collect(),
    ))
}

async fn validate_request_window(
    connection: &mut PgConnection,
    request: &AvailabilityCheckRequest,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, AppError> {
    if request.requested_start_at <= now {
        return Err(AppError::invalid_start_time());
    }

    let service_type_validation = repositories::validate_bookable_service_type(
        &mut *connection,
        &request.dealership_id,
        &request.service_type_id,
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
        request.requested_start_at,
        service_type_validation
            .duration_minutes
            .ok_or_else(AppError::service_type_not_found)?,
    )?;
    Ok(end_at)
}

fn build_decision(
    request: AvailabilityCheckRequest,
    end_at: DateTime<Utc>,
    technician_ids: Vec<String>,
    service_bay_ids: Vec<String>,
) -> AvailabilityDecision {
    let reason = if technician_ids.is_empty() {
        Some("NO_TECHNICIAN_AVAILABLE")
    } else if service_bay_ids.is_empty() {
        Some("NO_SERVICE_BAY_AVAILABLE")
    } else {
        None
    };

    AvailabilityDecision {
        response: AvailabilityCheckResponse {
            available: reason.is_none(),
            dealership_id: request.dealership_id,
            service_type_id: request.service_type_id,
            start_at: request.requested_start_at,
            end_at,
            technician_ids,
            service_bay_ids,
            reason,
        },
    }
}
