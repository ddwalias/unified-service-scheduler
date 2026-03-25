# Application Flow

This document explains the runtime flow of the Unified Service Scheduler backend end to end.

It covers:

- process startup
- router and handler flow
- request validation
- availability evaluation
- appointment creation
- appointment lookup
- error handling
- database guarantees
- seed and test flow

The code paths described here match the current implementation in `src/`.

## High-Level Architecture

The application is a small Axum service with three public API endpoints:

- `POST /api/v1/availability/check`
- `POST /api/v1/appointments`
- `GET /api/v1/appointments/{appointment_id}`

At a high level:

1. `main.rs` loads configuration, opens the PostgreSQL pool, runs migrations, optionally seeds the database, and starts the HTTP server.
2. `app.rs` builds the Axum router and installs tracing and request-id middleware.
3. `routes/` receives HTTP requests and converts them into typed application requests.
4. `services/` applies business rules and coordinates repository calls.
5. `repositories.rs` performs SQL queries and returns typed records.
6. `error.rs` converts application failures into stable JSON error responses.

## Startup Flow

The server starts in `src/main.rs`.

### 1. Configuration load

`Config::from_env()` reads:

- `DATABASE_URL`
- `APP_DATABASE_MAX_CONNECTIONS`
- `APP_HOST`
- `APP_PORT`
- `RUST_LOG`
- `APP_SEED_ON_START`

If `DATABASE_URL` is missing or connection-related values are invalid, startup fails before the server binds a socket.

### 2. Tracing initialization

`init_tracing()` configures the `tracing_subscriber` formatter using the configured log filter.

### 3. Database pool creation

`PgPoolOptions::new().max_connections(config.database_max_connections)` builds the shared PostgreSQL pool.

This pool is stored in `AppState` and shared across all requests.

### 4. Migration execution

`sqlx::migrate!("./migrations").run(&pool)` runs the SQL migration set before the server accepts traffic.

This ensures the schema exists before any request can hit the application.

### 5. Optional seed data

If `APP_SEED_ON_START=true`, `seed_database(&pool)` inserts deterministic sample records inside a transaction.

The seed creates:

- one dealership
- three service types
- three technicians
- technician qualification mappings
- two service bays
- one customer
- one vehicle
- one existing confirmed appointment

### 6. Router construction

`build_app(state)` creates the Axum router and attaches:

- the `/api/v1` route tree
- request-id generation
- request-id propagation
- HTTP tracing

### 7. Listener bind and serve

The app binds a TCP listener using `APP_HOST` and `APP_PORT`, then serves requests through `axum::serve`.

## Router and Middleware Flow

The router is built in `src/app.rs` and `src/routes/mod.rs`.

### Middleware layers

Every request passes through:

- `SetRequestIdLayer`, which creates an `x-request-id` header when one is missing
- `PropagateRequestIdLayer`, which forwards the request id downstream and back out to responses
- `TraceLayer`, which emits HTTP tracing events

### Route tree

`/api/v1` nests two subrouters:

- availability routes from `routes/availability.rs`
- appointment routes from `routes/appointments.rs`

## Shared Request Parsing and Validation Flow

The availability and create-appointment POST endpoints both use the same parsing pattern.

### 1. Axum extracts JSON

The route handler receives:

- `State<AppState>`
- `Result<Json<T>, JsonRejection>`

This allows the route to convert malformed JSON into the application’s standardized error format.

### 2. `validated_payload()` normalizes parsing behavior

`routes::validated_payload()`:

1. converts `JsonRejection` into `AppError::malformed_json()`
2. extracts the typed request body
3. calls `Validate::validate()` on the request

### 3. Request models sanitize inputs

The request DTOs live in `src/models/api.rs`.

Validation rules include:

- `dealership_id` and `service_type_id` must be non-empty after trim
- customer names, email, and phone must be non-empty
- email is lowercased during validation
- VIN is trimmed, uppercased, and checked for length and allowed characters

The validation layer performs only request-shape and field normalization checks. It does not query the database.

## Availability Check Flow

The availability endpoint is `POST /api/v1/availability/check`.

The route handler lives in `src/routes/availability.rs` and calls `services::availability::check_availability()`.

### Flow summary

1. Parse and validate the request body.
2. Acquire one PostgreSQL connection from the pool.
3. Run availability evaluation in read mode.
4. Return a JSON response with:
   - `available`
   - dealership and service type ids
   - `start_at`
   - derived `end_at`
   - optional `reason`

### Detailed steps

#### 1. Reject past or present start times

`requested_start_at` must be strictly greater than the server’s current UTC timestamp.

If not, the service returns `INVALID_START_TIME` with HTTP `422 Unprocessable Entity`.

#### 2. Validate dealership existence and activity

The service performs dealership and service-type validation in one repository query.

That query checks whether:

- the dealership exists and is active
- the service type exists and is active
- the service type belongs to the requested dealership

If the dealership is missing or inactive, the service returns `DEALERSHIP_NOT_FOUND` with HTTP `404 Not Found`.

#### 3. Validate service type existence and activity

If it does not exist, the service returns `SERVICE_TYPE_NOT_FOUND` with HTTP `404 Not Found`.

#### 4. Validate service ownership

The returned service type’s `dealership_id` must match the request’s `dealership_id`.

If it does not, the service returns `SERVICE_TYPE_INVALID_FOR_DEALERSHIP` with HTTP `422 Unprocessable Entity`.

#### 5. Derive the booking window

`calculate_end_at(start_at, duration_minutes)` computes the end timestamp from the request start time and the service type duration.

This keeps duration derivation centralized and prevents the client from controlling appointment length.

#### 6. Find one deterministic technician candidate

The repository searches active technicians in the requested dealership who:

- are qualified for the requested service type
- do not have an overlapping confirmed appointment in the requested time window

The query orders by `t.id` and returns only the first match.

This gives deterministic selection without fetching the full candidate set.

#### 7. Find one deterministic service bay candidate

The repository searches active service bays in the requested dealership that do not have an overlapping confirmed appointment in the requested time window.

The query orders by `sb.id` and returns only the first match.

#### 8. Build the response

The response is considered available only if both a technician and a bay were found.

Possible unavailability reasons:

- `NO_TECHNICIAN_AVAILABLE`
- `NO_SERVICE_BAY_AVAILABLE`

The service returns HTTP `200 OK` even when the slot is unavailable, because this is still a valid availability-check result.

## Appointment Creation Flow

The booking endpoint is `POST /api/v1/appointments`.

The route handler lives in `src/routes/appointments.rs` and calls `services::appointments::create_appointment()`.

### Flow summary

1. Parse and validate the request body.
2. Start a database transaction.
3. Re-run availability evaluation in reservation mode inside that transaction.
4. Upsert the customer by email.
5. Upsert the vehicle by VIN.
6. Reject the booking if the vehicle is already tied to a different customer.
7. Insert the appointment.
8. Commit the transaction.
9. Return the created appointment payload.

### Why availability is re-run during booking

Availability results are not trusted across requests.

Even if a client previously checked availability successfully, another request may have consumed the slot before the booking request arrives.

For that reason, booking always re-evaluates availability inside the transaction that performs the final write.

### Reservation mode

The booking path uses `reserve_availability()` instead of the read-only availability function.

This mode still validates dealership and service type the same way, but it selects resources using row-level locks:

- technician selection uses `FOR UPDATE OF t SKIP LOCKED`
- service bay selection uses `FOR UPDATE OF sb SKIP LOCKED`

This means concurrent transactions will not all attempt to reserve the exact same row if another transaction already holds it.

The lock scope is narrow:

- one technician row
- one service bay row

The appointment overlap rule is still enforced by the database during insert.

### Detailed create flow

#### 1. Start transaction

The service calls `pool.begin()` and uses that transaction for all remaining steps.

This keeps resource reservation, customer lookup, vehicle lookup, and final appointment insertion in one atomic unit.

#### 2. Re-run availability inside the transaction

The service converts the create request into an internal `AvailabilityCheckRequest` using `availability_request()`.

Then it calls `reserve_availability()` with `Utc::now()`.

This returns:

- the derived response window
- the selected technician id
- the selected service bay id

If no resource is available, booking fails with the same logical reason as the availability endpoint.

#### 3. Upsert customer by email

`upsert_customer()` uses `email` as the stable identity key.

Behavior:

- if the email is new, insert a new customer row
- if the email already exists, update only mutable columns when they actually changed
- if no update is needed, return the existing row without forcing a useless write

This avoids extra row churn for repeated bookings by the same customer.

#### 4. Upsert vehicle by VIN

`upsert_vehicle()` uses `vin` as the stable identity key.

Behavior:

- if the VIN is new, insert a new vehicle row
- if the VIN already exists for the same customer, update mutable vehicle fields only when they changed
- if no update is needed, return the existing vehicle row without forcing a useless write

The query does not allow the vehicle’s `customer_id` to change silently.

#### 5. Enforce vehicle ownership consistency

After the vehicle upsert returns, the service checks:

- `vehicle.customer_id == customer.id`

If they differ, the VIN already belongs to another customer and the service returns `VALIDATION_ERROR` with the vehicle/customer conflict message.

#### 6. Insert appointment

`insert_appointment()` writes the final booking row with:

- generated appointment id
- dealership id
- service type id
- selected technician id
- selected service bay id
- customer id
- vehicle id
- `start_at`
- `end_at`

The inserted row is returned immediately and converted into the API response type.

#### 7. Handle overlap races at insert time

Even with reservation mode, the final source of truth is the database.

The migration defines exclusion constraints that prevent overlapping appointments for:

- the same technician
- the same service bay

If the insert hits PostgreSQL error code `23P01`, the service maps it to `BOOKING_CONFLICT` with HTTP `409 Conflict`.

This is the final concurrency safety net.

#### 8. Commit transaction

If all writes succeed, the transaction commits and the appointment becomes durable and visible to other requests.

#### 9. Return response

The API responds with HTTP `201 Created` and the full appointment payload.

## Appointment Lookup Flow

The read endpoint is `GET /api/v1/appointments/{appointment_id}`.

The route handler lives in `src/routes/appointments.rs` and calls `services::appointments::get_appointment()`.

### Detailed steps

1. Extract `appointment_id` from the path.
2. Query `appointments` by primary key using `find_appointment_by_id()`.
3. If the row does not exist, return `APPOINTMENT_NOT_FOUND` with HTTP `404 Not Found`.
4. Convert the database row into `AppointmentResponse`.
5. Return HTTP `200 OK`.

This endpoint is intentionally simple. It performs no join fan-out and returns only the persisted booking record.

## Error Handling Flow

All application errors converge into `AppError` in `src/error.rs`.

### Error categories

- `Validation`
- `NotFound`
- `Conflict`
- `Internal`

### Response shape

Every error is returned as:

```json
{
  "error": {
    "code": "SOME_CODE",
    "message": "Human-readable message"
  }
}
```

### Status mapping

- validation errors return the status carried by the error
- not-found errors return `404`
- conflict errors return `409`
- internal errors return `500`

### Internal error behavior

Internal failures log the detailed message through `tracing::error!`, but the HTTP response exposes only a generic public message.

This prevents leaking raw database or server details to clients.

## Database Query and Concurrency Flow

The most important concurrency rule in this app is:

- availability checks are advisory
- appointment inserts are authoritative

### Advisory read path

The availability endpoint answers, "Is there at least one suitable technician and at least one suitable bay right now for this interval?"

It does not promise the slot will still be free later.

### Reservation path during booking

The booking endpoint narrows the race window by:

1. opening a transaction
2. selecting candidate rows with `FOR UPDATE ... SKIP LOCKED`
3. inserting the appointment inside the same transaction

### Authoritative write path

PostgreSQL exclusion constraints enforce the non-overlap rule at the table level.

That means even if two transactions race in a way the application layer did not anticipate, the database still rejects the invalid double-booking.

## Time Handling Flow

All persisted timestamps are UTC.

Important behaviors:

- request timestamps are parsed as `DateTime<Utc>`
- start-time validation compares against `Utc::now()`
- service duration is stored in minutes
- end time is derived on the server
- overlap logic uses half-open intervals `[start, end)`

The half-open interval means:

- a booking ending exactly when another begins is allowed
- any actual overlap in time is rejected

## Seed Flow

`seed_database()` runs in a transaction and uses `ON CONFLICT DO NOTHING` for deterministic sample data.

This makes local startup repeatable:

- migrations ensure the schema exists
- seed inserts baseline records if missing
- repeated startups do not duplicate seed rows

The seeded appointment intentionally creates an occupied interval so availability behavior can be demonstrated immediately.

## Test Flow

The integration tests in `tests/integration.rs` exercise the application through the Axum router instead of calling services directly.

### Test setup

Each test:

1. reads `DATABASE_URL`
2. connects to PostgreSQL
3. runs migrations
4. truncates all application tables
5. reseeds deterministic data
6. builds the Axum app with a real pool

### Covered scenarios

- availability correctly reports no technician availability for a seeded collision
- create appointment and fetch appointment round-trip
- concurrent booking allows only one success
- past start times are rejected

This test style verifies the full stack:

- route parsing
- validation
- service logic
- SQL queries
- transaction behavior
- error/status mapping

## Request Lifecycle Summary

For a normal `POST /api/v1/appointments` request, the full path is:

1. HTTP request enters Axum
2. request-id and tracing middleware run
3. route handler parses JSON
4. request model validates and normalizes fields
5. service opens a transaction
6. service validates dealership and service type
7. service derives `end_at`
8. service reserves one technician
9. service reserves one bay
10. service upserts customer
11. service upserts vehicle
12. service checks vehicle ownership consistency
13. service inserts appointment
14. database enforces no-overlap constraints
15. transaction commits
16. API returns the created appointment

For a normal `POST /api/v1/availability/check` request, the path is:

1. HTTP request enters Axum
2. request-id and tracing middleware run
3. route handler parses JSON
4. request model validates and normalizes fields
5. service validates dealership and service type
6. service derives `end_at`
7. service finds one matching technician
8. service finds one matching bay
9. API returns availability plus the computed window

For a normal `GET /api/v1/appointments/{appointment_id}` request, the path is:

1. HTTP request enters Axum
2. path parameter is extracted
3. service fetches the appointment row
4. API returns the stored record or a `404`

## Practical Mental Model

The easiest way to reason about the app is:

- `routes/` turn HTTP into typed requests
- `models/api.rs` cleans user input
- `services/availability.rs` decides whether the slot is viable
- `services/appointments.rs` turns that decision into a transactionally safe booking
- `repositories.rs` is the SQL boundary
- `error.rs` keeps failure responses consistent
- PostgreSQL exclusion constraints are the final guard against double booking
