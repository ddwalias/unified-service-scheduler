use chrono::Utc;
use sqlx::PgPool;
use tracing::instrument;
use uuid::Uuid;

use crate::{
    error::AppError,
    models::api::{AppointmentResponse, CreateAppointmentRequest},
    repositories::{self, NewAppointment},
    services::availability::{SelectedResources, reserve_availability},
};

#[instrument(skip(pool))]
pub async fn create_appointment(
    pool: &PgPool,
    request: &CreateAppointmentRequest,
) -> Result<AppointmentResponse, AppError> {
    let mut transaction = pool.begin().await.map_err(AppError::from)?;
    let availability_request = request.availability_request();
    let decision = reserve_availability(&mut transaction, availability_request, Utc::now()).await?;
    let SelectedResources {
        technician_id,
        service_bay_id,
    } = decision.selected_resources()?;

    let customer = repositories::upsert_customer(
        &mut *transaction,
        &new_prefixed_id("cust"),
        &request.customer.first_name,
        &request.customer.last_name,
        &request.customer.email,
        &request.customer.phone,
    )
    .await
    .map_err(AppError::from)?;

    let vehicle = repositories::upsert_vehicle(
        &mut *transaction,
        &new_prefixed_id("veh"),
        &request.vehicle.vin,
        &request.vehicle.registration_number,
        &request.vehicle.make,
        &request.vehicle.model,
    )
    .await
    .map_err(AppError::from)?;

    repositories::link_customer_vehicle(&mut *transaction, &customer.id, &vehicle.id)
        .await
        .map_err(AppError::from)?;

    let appointment_id = new_prefixed_id("apt");
    let appointment = NewAppointment {
        appointment_id: &appointment_id,
        dealership_id: &request.dealership_id,
        service_type_id: &request.service_type_id,
        technician_id,
        service_bay_id,
        customer_id: &customer.id,
        vehicle_id: &vehicle.id,
        start_at: decision.response.start_at,
        end_at: decision.response.end_at,
    };
    let created = repositories::insert_appointment(&mut *transaction, &appointment)
        .await
        .map_err(map_appointment_insert_error)?;

    transaction.commit().await.map_err(AppError::from)?;

    Ok(AppointmentResponse::from(created))
}

pub async fn get_appointment(
    pool: &PgPool,
    appointment_id: &str,
) -> Result<AppointmentResponse, AppError> {
    let appointment = repositories::find_appointment_by_id(pool, appointment_id)
        .await
        .map_err(AppError::from)?
        .ok_or_else(AppError::appointment_not_found)?;

    Ok(AppointmentResponse::from(appointment))
}

fn new_prefixed_id(prefix: &str) -> String {
    format!("{prefix}_{}", Uuid::new_v4().simple())
}

fn map_appointment_insert_error(error: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(database_error) = &error
        && matches!(database_error.code().as_deref(), Some("23P01"))
    {
        return AppError::booking_conflict();
    }

    AppError::from(error)
}
