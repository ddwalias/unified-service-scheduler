use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;

use crate::models::api::AppointmentResponse;

#[derive(Debug, Clone, FromRow)]
pub struct Dealership {
    pub id: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct ServiceType {
    pub id: String,
    pub dealership_id: String,
    pub duration_minutes: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct Customer {
    pub id: String,
    pub email: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct Vehicle {
    pub id: String,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct AppointmentRecord {
    pub appointment_id: String,
    pub dealership_id: String,
    pub service_type_id: String,
    pub technician_id: String,
    pub service_bay_id: String,
    pub customer_id: String,
    pub vehicle_id: String,
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

impl From<AppointmentRecord> for AppointmentResponse {
    fn from(value: AppointmentRecord) -> Self {
        Self {
            appointment_id: value.appointment_id,
            dealership_id: value.dealership_id,
            service_type_id: value.service_type_id,
            technician_id: value.technician_id,
            service_bay_id: value.service_bay_id,
            customer_id: value.customer_id,
            vehicle_id: value.vehicle_id,
            start_at: value.start_at,
            end_at: value.end_at,
            created_at: value.created_at,
        }
    }
}
