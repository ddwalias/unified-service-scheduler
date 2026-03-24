use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use unified_service_scheduler::{app::build_app, seed::seed_database, state::AppState};

async fn test_pool() -> Option<PgPool> {
    let database_url = std::env::var("DATABASE_URL").ok()?;
    let pool = PgPool::connect(&database_url).await.ok()?;
    sqlx::migrate!("./migrations").run(&pool).await.ok()?;
    sqlx::query(
        r#"
        TRUNCATE appointments, vehicles, customers, technician_qualifications, technicians, service_bays, service_types, dealerships
        RESTART IDENTITY CASCADE
        "#,
    )
    .execute(&pool)
    .await
    .ok()?;
    seed_database(&pool).await.ok()?;
    Some(pool)
}

async fn response_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn api_docs_are_served() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://postgres:postgres@localhost/unified_service_scheduler")
        .unwrap();
    let app = build_app(AppState { pool });

    let ui = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/swagger-ui/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ui.status(), StatusCode::OK);

    let spec = app
        .oneshot(
            Request::builder()
                .uri("/apidoc/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(spec.status(), StatusCode::OK);

    let payload = response_json(spec).await;
    assert!(payload["paths"]["/api/v1/appointments"].is_object());
    assert!(payload["paths"]["/api/v1/availability/check"].is_object());
}

#[tokio::test]
async fn availability_check_reports_unavailable_when_technician_is_booked() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/availability/check")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "full_service",
                "requested_start_at": "2099-01-15T09:00:00Z"
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let payload = response_json(response).await;
    assert_eq!(payload["available"], false);
    assert_eq!(payload["reason"], "NO_TECHNICIAN_AVAILABLE");
}

#[tokio::test]
async fn availability_check_returns_all_available_technicians_and_bays() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/availability/check")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "oil_change",
                "requested_start_at": "2099-01-15T12:00:00Z"
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let payload = response_json(response).await;
    assert_eq!(payload["available"], true);
    assert_eq!(payload["technician_ids"], json!(["tech_001", "tech_002"]));
    assert_eq!(payload["service_bay_ids"], json!(["bay_001", "bay_002"]));
}

#[tokio::test]
async fn create_and_get_appointment_round_trip() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/appointments")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "oil_change",
                "requested_start_at": "2099-01-15T12:00:00Z",
                "customer": {
                    "first_name": "Alex",
                    "last_name": "Morgan",
                    "email": "alex@example.com",
                    "phone": "+6599999999"
                },
                "vehicle": {
                    "vin": "WVWZZZ1JZXW000011",
                    "registration_number": "SBA1234X",
                    "make": "Toyota",
                    "model": "Corolla"
                }
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created = response_json(response).await;
    let appointment_id = created["appointment_id"].as_str().unwrap().to_string();

    let get_request = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/appointments/{appointment_id}"))
        .body(Body::empty())
        .unwrap();

    let get_response = app.oneshot(get_request).await.unwrap();
    assert_eq!(get_response.status(), StatusCode::OK);
    let fetched = response_json(get_response).await;

    assert_eq!(fetched["appointment_id"], appointment_id);
}

#[tokio::test]
async fn same_vehicle_can_be_booked_by_different_customers() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let first_request = Request::builder()
        .method("POST")
        .uri("/api/v1/appointments")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "oil_change",
                "requested_start_at": "2099-01-15T12:00:00Z",
                "customer": {
                    "first_name": "Alex",
                    "last_name": "Morgan",
                    "email": "alex@example.com",
                    "phone": "+6599999999"
                },
                "vehicle": {
                    "vin": "WVWZZZ1JZXW000031",
                    "registration_number": "SBA1234X",
                    "make": "Toyota",
                    "model": "Corolla"
                }
            })
            .to_string(),
        ))
        .unwrap();

    let first_response = app.clone().oneshot(first_request).await.unwrap();
    assert_eq!(first_response.status(), StatusCode::CREATED);

    let second_request = Request::builder()
        .method("POST")
        .uri("/api/v1/appointments")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "oil_change",
                "requested_start_at": "2099-01-16T12:00:00Z",
                "customer": {
                    "first_name": "Jamie",
                    "last_name": "Lee",
                    "email": "jamie@example.com",
                    "phone": "+6599999998"
                },
                "vehicle": {
                    "vin": "WVWZZZ1JZXW000031",
                    "registration_number": "SBA1234X",
                    "make": "Toyota",
                    "model": "Corolla"
                }
            })
            .to_string(),
        ))
        .unwrap();

    let second_response = app.oneshot(second_request).await.unwrap();
    assert_eq!(second_response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn concurrent_booking_only_confirms_one_request() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let payload = json!({
        "dealership_id": "dealer_001",
        "service_type_id": "full_service",
        "requested_start_at": "2099-01-15T12:00:00Z",
        "customer": {
            "first_name": "Alex",
            "last_name": "Morgan",
            "email": "alex@example.com",
            "phone": "+6599999999"
        },
        "vehicle": {
            "vin": "WVWZZZ1JZXW000021",
            "registration_number": "SBA1234X",
            "make": "Toyota",
            "model": "Corolla"
        }
    })
    .to_string();

    let first_app = app.clone();
    let second_app = app.clone();

    let first = tokio::spawn(async move {
        first_app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/appointments")
                    .header("content-type", "application/json")
                    .body(Body::from(payload))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    });

    let second = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        second_app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/appointments")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "dealership_id": "dealer_001",
                            "service_type_id": "full_service",
                            "requested_start_at": "2099-01-15T12:00:00Z",
                            "customer": {
                                "first_name": "Jamie",
                                "last_name": "Lee",
                                "email": "jamie@example.com",
                                "phone": "+6599999998"
                            },
                            "vehicle": {
                                "vin": "WVWZZZ1JZXW000022",
                                "registration_number": "SBA1234Y",
                                "make": "Honda",
                                "model": "Civic"
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    });

    let (first_status, second_status) = tokio::join!(first, second);
    let statuses = [first_status.unwrap(), second_status.unwrap()];
    let success_count = statuses
        .iter()
        .filter(|status| **status == StatusCode::CREATED)
        .count();
    let conflict_count = statuses
        .iter()
        .filter(|status| **status == StatusCode::CONFLICT)
        .count();

    assert_eq!(success_count, 1);
    assert_eq!(conflict_count, 1);
}

#[tokio::test]
async fn past_start_time_is_rejected() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping integration test; DATABASE_URL is not available");
        return;
    };

    let app = build_app(AppState { pool });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/availability/check")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "dealership_id": "dealer_001",
                "service_type_id": "oil_change",
                "requested_start_at": (Utc::now() - Duration::minutes(5)).to_rfc3339()
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
