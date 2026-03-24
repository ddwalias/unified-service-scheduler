use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::AppError;

pub trait Validate {
    fn validate(&mut self) -> Result<(), AppError>;
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AvailabilityCheckRequest {
    #[schema(example = "dealer_001")]
    pub dealership_id: String,
    #[schema(example = "oil_change")]
    pub service_type_id: String,
    #[schema(example = "2099-01-15T12:00:00Z", value_type = String)]
    pub requested_start_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AvailabilityCheckResponse {
    #[schema(example = true)]
    pub available: bool,
    #[schema(example = "dealer_001")]
    pub dealership_id: String,
    #[schema(example = "oil_change")]
    pub service_type_id: String,
    #[schema(example = "2099-01-15T12:00:00Z", value_type = String)]
    pub start_at: DateTime<Utc>,
    #[schema(example = "2099-01-15T12:30:00Z", value_type = String)]
    pub end_at: DateTime<Utc>,
    #[schema(example = json!(["tech_001", "tech_002"]))]
    pub technician_ids: Vec<String>,
    #[schema(example = json!(["bay_001", "bay_002"]))]
    pub service_bay_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "NO_TECHNICIAN_AVAILABLE", nullable = true)]
    pub reason: Option<&'static str>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAppointmentRequest {
    #[schema(example = "dealer_001")]
    pub dealership_id: String,
    #[schema(example = "oil_change")]
    pub service_type_id: String,
    #[schema(example = "2099-01-15T12:00:00Z", value_type = String)]
    pub requested_start_at: DateTime<Utc>,
    pub customer: CustomerInput,
    pub vehicle: VehicleInput,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CustomerInput {
    #[schema(example = "Alex")]
    pub first_name: String,
    #[schema(example = "Morgan")]
    pub last_name: String,
    #[schema(example = "alex@example.com")]
    pub email: String,
    #[schema(example = "+6599999999")]
    pub phone: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VehicleInput {
    #[schema(example = "WVWZZZ1JZXW000011")]
    pub vin: String,
    #[schema(example = "SBA1234X")]
    pub registration_number: String,
    #[schema(example = "Toyota")]
    pub make: String,
    #[schema(example = "Corolla")]
    pub model: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AppointmentResponse {
    #[schema(example = "appt_001")]
    pub appointment_id: String,
    #[schema(example = "dealer_001")]
    pub dealership_id: String,
    #[schema(example = "oil_change")]
    pub service_type_id: String,
    #[schema(example = "tech_001")]
    pub technician_id: String,
    #[schema(example = "bay_001")]
    pub service_bay_id: String,
    #[schema(example = "cust_001")]
    pub customer_id: String,
    #[schema(example = "veh_001")]
    pub vehicle_id: String,
    #[schema(example = "2099-01-15T12:00:00Z", value_type = String)]
    pub start_at: DateTime<Utc>,
    #[schema(example = "2099-01-15T12:30:00Z", value_type = String)]
    pub end_at: DateTime<Utc>,
    #[schema(example = "2099-01-10T08:30:00Z", value_type = String)]
    pub created_at: DateTime<Utc>,
}

impl Validate for AvailabilityCheckRequest {
    fn validate(&mut self) -> Result<(), AppError> {
        self.dealership_id = validate_required("dealership_id", &self.dealership_id)?;
        self.service_type_id = validate_required("service_type_id", &self.service_type_id)?;
        Ok(())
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
