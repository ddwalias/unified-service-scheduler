use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Unified Service Scheduler API",
        version = "0.1.0",
        description = "Booking and availability API for dealership service scheduling."
    ),
    tags(
        (name = "availability", description = "Availability snapshots for requested appointment windows."),
        (name = "appointments", description = "Appointment creation and lookup endpoints.")
    )
)]
pub struct ApiDoc;
