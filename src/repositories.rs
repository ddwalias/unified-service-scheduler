use chrono::{DateTime, Utc};
use sqlx::{Executor, PgConnection, Postgres};

use crate::models::db::{AppointmentRecord, Customer, Vehicle};

#[derive(Debug, Clone, Copy)]
pub struct NewAppointment<'a> {
    pub appointment_id: &'a str,
    pub dealership_id: &'a str,
    pub service_type_id: &'a str,
    pub technician_id: &'a str,
    pub service_bay_id: &'a str,
    pub customer_id: &'a str,
    pub vehicle_id: &'a str,
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct BookableServiceTypeValidation {
    pub active_dealership_exists: bool,
    pub active_service_type_exists: bool,
    pub service_type_belongs_to_dealership: bool,
    pub duration_minutes: Option<i32>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct AvailabilitySnapshot {
    pub active_dealership_exists: bool,
    pub active_service_type_exists: bool,
    pub service_type_belongs_to_dealership: bool,
    pub duration_minutes: Option<i32>,
    pub end_at: Option<DateTime<Utc>>,
    pub technician_id: Option<String>,
    pub service_bay_id: Option<String>,
}

pub struct AvailableResources {
    pub technician_ids: Vec<String>,
    pub service_bay_ids: Vec<String>,
}

pub async fn validate_bookable_service_type<'e, E>(
    executor: E,
    dealership_id: &str,
    service_type_id: &str,
) -> Result<BookableServiceTypeValidation, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, BookableServiceTypeValidation>(
        r"
        SELECT
          EXISTS(
            SELECT 1
            FROM dealerships d
            WHERE d.id = $1
              AND d.is_active = TRUE
          ) AS active_dealership_exists,
          EXISTS(
            SELECT 1
            FROM service_types st
            WHERE st.id = $2
              AND st.is_active = TRUE
          ) AS active_service_type_exists,
          EXISTS(
            SELECT 1
            FROM service_types st
            WHERE st.id = $2
              AND st.dealership_id = $1
          ) AS service_type_belongs_to_dealership,
          (
            SELECT st.duration_minutes
            FROM service_types st
            INNER JOIN dealerships d ON d.id = st.dealership_id
            WHERE d.id = $1
              AND d.is_active = TRUE
              AND st.id = $2
              AND st.dealership_id = $1
              AND st.is_active = TRUE
          ) AS duration_minutes
        ",
    )
    .bind(dealership_id)
    .bind(service_type_id)
    .fetch_one(executor)
    .await
}

pub async fn find_available_technician_id<'e, E>(
    executor: E,
    dealership_id: &str,
    service_type_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Option<String>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar::<_, String>(
        r"
        SELECT t.id
        FROM technicians t
        INNER JOIN technician_qualifications tq
          ON tq.technician_id = t.id
         AND tq.service_type_id = $2
        WHERE t.dealership_id = $1
          AND t.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.technician_id = t.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($3, $4, '[)')
          )
        ORDER BY t.id
        LIMIT 1
        ",
    )
    .bind(dealership_id)
    .bind(service_type_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_optional(executor)
    .await
}

pub async fn find_available_service_bay_id<'e, E>(
    executor: E,
    dealership_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Option<String>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar::<_, String>(
        r"
        SELECT sb.id
        FROM service_bays sb
        WHERE sb.dealership_id = $1
          AND sb.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.service_bay_id = sb.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($2, $3, '[)')
          )
        ORDER BY sb.id
        LIMIT 1
        ",
    )
    .bind(dealership_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_optional(executor)
    .await
}

pub async fn find_available_resources_observe(
    connection: &mut PgConnection,
    dealership_id: &str,
    service_type_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<AvailableResources, sqlx::Error> {
    let technician_ids = find_available_technician_ids_observe(
        &mut *connection,
        dealership_id,
        service_type_id,
        start_at,
        end_at,
    )
    .await?;

    let service_bay_ids =
        find_available_service_bay_ids_observe(&mut *connection, dealership_id, start_at, end_at)
            .await?;

    Ok(AvailableResources {
        technician_ids,
        service_bay_ids,
    })
}

pub async fn find_available_technician_ids_observe(
    connection: &mut PgConnection,
    dealership_id: &str,
    service_type_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        r"
        SELECT t.id
        FROM technicians t
        INNER JOIN technician_qualifications tq
          ON tq.technician_id = t.id
         AND tq.service_type_id = $2
        WHERE t.dealership_id = $1
          AND t.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.technician_id = t.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($3, $4, '[)')
          )
        ORDER BY t.id
        ",
    )
    .bind(dealership_id)
    .bind(service_type_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_all(&mut *connection)
    .await
}

pub async fn find_available_service_bay_ids_observe(
    connection: &mut PgConnection,
    dealership_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        r"
        SELECT sb.id
        FROM service_bays sb
        WHERE sb.dealership_id = $1
          AND sb.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.service_bay_id = sb.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($2, $3, '[)')
          )
        ORDER BY sb.id
        ",
    )
    .bind(dealership_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_all(&mut *connection)
    .await
}

pub async fn reserve_available_technician_id<'e, E>(
    executor: E,
    dealership_id: &str,
    service_type_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Option<String>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar::<_, String>(
        r"
        SELECT t.id
        FROM technicians t
        INNER JOIN technician_qualifications tq
          ON tq.technician_id = t.id
         AND tq.service_type_id = $2
        WHERE t.dealership_id = $1
          AND t.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.technician_id = t.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($3, $4, '[)')
          )
        ORDER BY t.id
        LIMIT 1
        FOR UPDATE OF t SKIP LOCKED
        ",
    )
    .bind(dealership_id)
    .bind(service_type_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_optional(executor)
    .await
}

pub async fn reserve_available_service_bay_id<'e, E>(
    executor: E,
    dealership_id: &str,
    start_at: DateTime<Utc>,
    end_at: DateTime<Utc>,
) -> Result<Option<String>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar::<_, String>(
        r"
        SELECT sb.id
        FROM service_bays sb
        WHERE sb.dealership_id = $1
          AND sb.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1
            FROM appointments a
            WHERE a.service_bay_id = sb.id
              AND tstzrange(a.start_at, a.end_at, '[)') && tstzrange($2, $3, '[)')
          )
        ORDER BY sb.id
        LIMIT 1
        FOR UPDATE OF sb SKIP LOCKED
        ",
    )
    .bind(dealership_id)
    .bind(start_at)
    .bind(end_at)
    .fetch_optional(executor)
    .await
}

pub async fn upsert_customer<'e, E>(
    executor: E,
    id: &str,
    first_name: &str,
    last_name: &str,
    email: &str,
    phone: &str,
) -> Result<Customer, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, Customer>(
        r"
        WITH upserted AS (
            INSERT INTO customers (id, first_name, last_name, email, phone)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (email) DO UPDATE
            SET first_name = EXCLUDED.first_name,
                last_name = EXCLUDED.last_name,
                phone = EXCLUDED.phone
            WHERE customers.first_name IS DISTINCT FROM EXCLUDED.first_name
               OR customers.last_name IS DISTINCT FROM EXCLUDED.last_name
               OR customers.phone IS DISTINCT FROM EXCLUDED.phone
            RETURNING id, email
        )
        SELECT id, email
        FROM upserted
        UNION ALL
        SELECT c.id, c.email
        FROM customers c
        WHERE c.email = $4
          AND NOT EXISTS (SELECT 1 FROM upserted)
        LIMIT 1
        ",
    )
    .bind(id)
    .bind(first_name)
    .bind(last_name)
    .bind(email)
    .bind(phone)
    .fetch_one(executor)
    .await
}

pub async fn upsert_vehicle<'e, E>(
    executor: E,
    id: &str,
    vin: &str,
    registration_number: &str,
    make: &str,
    model: &str,
) -> Result<Vehicle, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, Vehicle>(
        r"
        WITH upserted AS (
            INSERT INTO vehicles (id, vin, registration_number, make, model)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (vin) DO UPDATE
            SET registration_number = EXCLUDED.registration_number,
                make = EXCLUDED.make,
                model = EXCLUDED.model
            WHERE vehicles.registration_number IS DISTINCT FROM EXCLUDED.registration_number
               OR vehicles.make IS DISTINCT FROM EXCLUDED.make
               OR vehicles.model IS DISTINCT FROM EXCLUDED.model
            RETURNING id
        )
        SELECT id
        FROM upserted
        UNION ALL
        SELECT v.id
        FROM vehicles v
        WHERE v.vin = $2
          AND NOT EXISTS (SELECT 1 FROM upserted)
        LIMIT 1
        ",
    )
    .bind(id)
    .bind(vin)
    .bind(registration_number)
    .bind(make)
    .bind(model)
    .fetch_one(executor)
    .await
}

pub async fn link_customer_vehicle<'e, E>(
    executor: E,
    customer_id: &str,
    vehicle_id: &str,
) -> Result<(), sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        r"
        INSERT INTO customer_vehicles (customer_id, vehicle_id)
        VALUES ($1, $2)
        ON CONFLICT (customer_id, vehicle_id) DO NOTHING
        ",
    )
    .bind(customer_id)
    .bind(vehicle_id)
    .execute(executor)
    .await?;

    Ok(())
}

pub async fn insert_appointment<'e, E>(
    executor: E,
    appointment: &NewAppointment<'_>,
) -> Result<AppointmentRecord, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, AppointmentRecord>(
        r#"
        INSERT INTO appointments (
          id,
          dealership_id,
          service_type_id,
          technician_id,
          service_bay_id,
          customer_id,
          vehicle_id,
          start_at,
          end_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING
          id AS appointment_id,
          dealership_id,
          service_type_id,
          technician_id,
          service_bay_id,
          customer_id,
          vehicle_id,
          start_at,
          end_at,
          created_at
        "#,
    )
    .bind(appointment.appointment_id)
    .bind(appointment.dealership_id)
    .bind(appointment.service_type_id)
    .bind(appointment.technician_id)
    .bind(appointment.service_bay_id)
    .bind(appointment.customer_id)
    .bind(appointment.vehicle_id)
    .bind(appointment.start_at)
    .bind(appointment.end_at)
    .fetch_one(executor)
    .await
}

pub async fn find_appointment_by_id<'e, E>(
    executor: E,
    appointment_id: &str,
) -> Result<Option<AppointmentRecord>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, AppointmentRecord>(
        r#"
        SELECT
          id AS appointment_id,
          dealership_id,
          service_type_id,
          technician_id,
          service_bay_id,
          customer_id,
          vehicle_id,
          start_at,
          end_at,
          created_at
        FROM appointments
        WHERE id = $1
        "#,
    )
    .bind(appointment_id)
    .fetch_optional(executor)
    .await
}
