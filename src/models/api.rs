use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub trait Validate {
    fn validate(&mut self) -> Result<(), AppError>;
}

#[derive(Debug, Deserialize)]
pub struct AvailabilityCheckRequest {
    pub dealership_id: String,
    pub service_type_id: String,
    pub requested_start_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct AvailabilityCheckResponse {
    pub available: bool,
    pub dealership_id: String,
    pub service_type_id: String,
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
    pub technician_ids: Vec<String>,
    pub service_bay_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAppointmentRequest {
    pub dealership_id: String,
    pub service_type_id: String,
    pub requested_start_at: DateTime<Utc>,
    pub customer: CustomerInput,
    pub vehicle: VehicleInput,
}

#[derive(Debug, Deserialize)]
pub struct CustomerInput {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
}

#[derive(Debug, Deserialize)]
pub struct VehicleInput {
    pub vin: String,
    pub registration_number: String,
    pub make: String,
    pub model: String,
}

#[derive(Debug, Serialize)]
pub struct AppointmentResponse {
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

impl AvailabilityCheckRequest {
    pub fn into_response(
        self,
        end_at: DateTime<Utc>,
        available: bool,
        reason: Option<&'static str>,
    ) -> AvailabilityCheckResponse {
        AvailabilityCheckResponse {
            available,
            dealership_id: self.dealership_id,
            service_type_id: self.service_type_id,
            start_at: self.requested_start_at,
            end_at,
            technician_ids: Vec::new(),
            service_bay_ids: Vec::new(),
            reason,
        }
    }
}

impl Validate for AvailabilityCheckRequest {
    fn validate(&mut self) -> Result<(), AppError> {
        self.dealership_id = validate_required("dealership_id", &self.dealership_id)?;
        self.service_type_id = validate_required("service_type_id", &self.service_type_id)?;
        Ok(())
    }
}

impl CreateAppointmentRequest {
    pub fn availability_request(&self) -> AvailabilityCheckRequest {
        AvailabilityCheckRequest {
            dealership_id: self.dealership_id.clone(),
            service_type_id: self.service_type_id.clone(),
            requested_start_at: self.requested_start_at,
        }
    }
}

impl Validate for CreateAppointmentRequest {
    fn validate(&mut self) -> Result<(), AppError> {
        self.dealership_id = validate_required("dealership_id", &self.dealership_id)?;
        self.service_type_id = validate_required("service_type_id", &self.service_type_id)?;

        self.customer.first_name =
            validate_required("customer.first_name", &self.customer.first_name)?;
        self.customer.last_name =
            validate_required("customer.last_name", &self.customer.last_name)?;
        self.customer.email =
            validate_required("customer.email", &self.customer.email)?.to_lowercase();
        self.customer.phone = validate_required("customer.phone", &self.customer.phone)?;

        self.vehicle.vin = validate_vin(&self.vehicle.vin)?;
        self.vehicle.registration_number = validate_required(
            "vehicle.registration_number",
            &self.vehicle.registration_number,
        )?;
        self.vehicle.make = validate_required("vehicle.make", &self.vehicle.make)?;
        self.vehicle.model = validate_required("vehicle.model", &self.vehicle.model)?;

        Ok(())
    }
}

fn validate_required(field: &str, value: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "VALIDATION_ERROR",
            format!("{field} is required."),
            axum::http::StatusCode::BAD_REQUEST,
        ));
    }

    Ok(trimmed.to_string())
}

fn validate_vin(value: &str) -> Result<String, AppError> {
    let normalized = value.trim().to_uppercase();
    let valid_length = (11..=17).contains(&normalized.len());
    let valid_chars = normalized.chars().all(|character| {
        character.is_ascii_alphanumeric() && !matches!(character, 'I' | 'O' | 'Q')
    });

    if valid_length && valid_chars {
        Ok(normalized)
    } else {
        Err(AppError::validation(
            "VALIDATION_ERROR",
            "vehicle.vin must be 11-17 alphanumeric characters excluding I, O, and Q.",
            axum::http::StatusCode::BAD_REQUEST,
        ))
    }
}
