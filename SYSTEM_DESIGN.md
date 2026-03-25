# System Design

This document describes the current system design of the Unified Service Scheduler backend in this repository.

It is intentionally implementation-aligned. The goal is to explain how the service works today, what invariants it protects, and where the main scale and operational tradeoffs sit.

## 1. Goals

The service is designed to solve a narrow scheduling problem for dealership service operations:

- check whether a requested time window is bookable
- create an appointment with deterministic technician and bay assignment
- retrieve a previously created appointment
- prevent overlapping bookings for the same technician or service bay

Out of scope for the current system:

- payments and billing
- appointment cancellation and rescheduling workflows
- technician shift planning
- waitlists and reservation holds
- notifications
- multi-region or cross-database replication

## 2. High-Level Architecture

The system is a single stateless Rust API service backed by PostgreSQL.

```text
Client
  |
  v
Axum HTTP API
  |
  +--> Route layer
  +--> Validation and error mapping
  +--> Service layer
  +--> Repository / SQLx query layer
  |
  v
PostgreSQL
```

At runtime the service also exposes generated OpenAPI documentation through Swagger UI.

## 3. Runtime Topology

### Application Node

The application process:

- loads configuration from environment variables
- opens a PostgreSQL connection pool
- runs embedded migrations on startup
- optionally seeds deterministic sample data
- serves the HTTP API and Swagger UI

The startup flow is implemented in [main.rs](/home/walias/Projects/unified-service-scheduler-2/src/main.rs) and [app.rs](/home/walias/Projects/unified-service-scheduler-2/src/app.rs).

### Database Node

PostgreSQL is the single system of record.

It stores:

- dealership master data
- service types and durations
- technicians and qualifications
- service bays
- customers
- vehicles
- customer-to-vehicle relationships
- appointments

The database is also responsible for the final overlap guarantee on appointments.

## 4. Layered Design

### 4.1 Route Layer

The route layer is responsible for:

- binding HTTP methods and paths
- request extraction
- invoking request validation
- returning JSON responses
- publishing OpenAPI metadata through `utoipa-axum`

Relevant files:

- [app.rs](/home/walias/Projects/unified-service-scheduler-2/src/app.rs)
- [routes/mod.rs](/home/walias/Projects/unified-service-scheduler-2/src/routes/mod.rs)
- [routes/availability.rs](/home/walias/Projects/unified-service-scheduler-2/src/routes/availability.rs)
- [routes/appointments.rs](/home/walias/Projects/unified-service-scheduler-2/src/routes/appointments.rs)

### 4.2 Service Layer

The service layer contains business workflow logic and transaction boundaries.

It is responsible for:

- start-time validation against current time
- end-time derivation from service duration
- read-only availability decisions
- transactional booking flow
- assembling API-facing response objects

Relevant files:

- [services/availability.rs](/home/walias/Projects/unified-service-scheduler-2/src/services/availability.rs)
- [services/appointments.rs](/home/walias/Projects/unified-service-scheduler-2/src/services/appointments.rs)

### 4.3 Repository Layer

The repository layer owns the SQL.

It is responsible for:

- service-type validation queries
- availability selection queries
- reservation queries with row locking
- customer and vehicle upserts
- join-table maintenance for `customer_vehicles`
- appointment insertion and lookup

Relevant file:

- [repositories.rs](/home/walias/Projects/unified-service-scheduler-2/src/repositories.rs)

### 4.4 Domain and Model Layer

Supporting logic and data shapes live in:

- [domain](/home/walias/Projects/unified-service-scheduler-2/src/domain.rs) for interval math
- [models/api.rs](/home/walias/Projects/unified-service-scheduler-2/src/models/api.rs) for request and response contracts
- [models/db.rs](/home/walias/Projects/unified-service-scheduler-2/src/models/db.rs) for database record mappings
- [error.rs](/home/walias/Projects/unified-service-scheduler-2/src/error.rs) for domain-specific error translation

## 5. API Surface

Current public endpoints:

- `POST /api/v1/availability/check`
- `POST /api/v1/appointments`
- `GET /api/v1/appointments/{appointment_id}`
- `GET /swagger-ui/`
- `GET /apidoc/openapi.json`

### Availability Check

Input:

- dealership id
- service type id
- requested UTC start time

Output:

- whether the slot is bookable
- computed end time
- ordered list of available technician ids
- ordered list of available bay ids
- optional reason when not bookable

### Appointment Create

Input:

- dealership id
- service type id
- requested UTC start time
- customer payload
- vehicle payload

Output:

- persisted appointment identifiers
- assigned technician and bay
- normalized start and end times
- created timestamp

### Appointment Get

Input:

- appointment id

Output:

- persisted appointment record

## 6. Core Data Model

The scheduling model centers on `appointments`.

```text
dealerships
  ├─< service_types
  ├─< technicians
  │    └─< technician_qualifications >─ service_types
  └─< service_bays

customers
  └─< customer_vehicles >─ vehicles

appointments
  ├─> dealerships
  ├─> service_types
  ├─> technicians
  ├─> service_bays
  ├─> customers
  └─> vehicles
```

Important modeling choices:

- `service_types.duration_minutes` is the source of truth for appointment length
- a technician must be qualified for the selected service type
- a vehicle may be linked to multiple customers through `customer_vehicles`
- VIN is the reuse key for vehicles
- email is the reuse key for customers

For schema details see [DATABASE_SCHEMA.md](/home/walias/Projects/unified-service-scheduler-2/DATABASE_SCHEMA.md).

## 7. Request Flows

### 7.1 Availability Check Flow

The availability flow is read-only.

1. The request is parsed and validated.
2. The service verifies that the start time is in the future.
3. The repository checks:
   - active dealership exists
   - active service type exists
   - service type belongs to dealership
4. The service derives `end_at` from `duration_minutes`.
5. The repository fetches:
   - all active qualified technicians without overlapping appointments
   - all active bays without overlapping appointments
6. The service builds the response and returns availability plus ordered candidate ids.

This path is implemented by:

- [routes/availability.rs](/home/walias/Projects/unified-service-scheduler-2/src/routes/availability.rs)
- [services/availability.rs](/home/walias/Projects/unified-service-scheduler-2/src/services/availability.rs)
- [repositories.rs](/home/walias/Projects/unified-service-scheduler-2/src/repositories.rs)

### 7.2 Appointment Creation Flow

The booking flow is transactional.

1. Start a PostgreSQL transaction.
2. Re-run request window validation and service-type validation.
3. Reserve one technician with `FOR UPDATE ... SKIP LOCKED`.
4. Reserve one service bay with `FOR UPDATE ... SKIP LOCKED`.
5. Upsert customer by email.
6. Upsert vehicle by VIN.
7. Link the customer and vehicle in `customer_vehicles`.
8. Insert the appointment.
9. Commit the transaction.

If the final insert hits the PostgreSQL exclusion constraint, the service returns `BOOKING_CONFLICT`.

This path is implemented by:

- [services/appointments.rs](/home/walias/Projects/unified-service-scheduler-2/src/services/appointments.rs)
- [services/availability.rs](/home/walias/Projects/unified-service-scheduler-2/src/services/availability.rs)
- [repositories.rs](/home/walias/Projects/unified-service-scheduler-2/src/repositories.rs)

### 7.3 Appointment Retrieval Flow

1. Look up the appointment by id.
2. Return the mapped API response.
3. If no row exists, return `APPOINTMENT_NOT_FOUND`.

## 8. Consistency Model

This system intentionally uses a hybrid application-plus-database consistency model.

### Read Semantics

`POST /availability/check` is observational.

It answers:

- what appears bookable from committed appointment state right now

It does not guarantee that a later booking attempt will succeed under contention.

### Reservation Semantics

`POST /appointments` is reservational.

It answers:

- whether the system can safely reserve and persist a booking now

This uses row locks and a final database constraint to resolve races safely.

### Why the Database Is Still Authoritative

Correctness does not rely on the application alone.

The database still enforces the final invariant through appointment overlap constraints. That is what prevents silent double-booking when two requests race.

## 9. Concurrency Strategy

The system has two different concurrency behaviors by design.

### Read-Only Availability

The observe path:

- avoids row locking
- returns full lists of currently available technicians and bays
- is optimized for readability and straightforward query plans

### Booking Path

The reservation path:

- runs inside a transaction
- locks candidate technician and bay rows
- uses `SKIP LOCKED` to avoid waiting behind a currently selected resource
- still depends on the final appointment constraint to prevent overlapping commits

Tradeoff:

- throughput and low latency under contention are improved
- assignment order remains deterministic among currently lockable candidates
- a resource that is not yet committed may still be temporarily unavailable for booking because another transaction is holding its row lock

## 10. Database Design and Performance Notes

The database schema is tuned around range-overlap checks on `appointments`.

Important properties:

- appointments are stored with UTC `start_at` and `end_at`
- overlap uses PostgreSQL range semantics with half-open intervals `[start, end)`
- exclusion constraints prevent overlapping appointments on:
  - `technician_id`
  - `service_bay_id`
- supporting indexes are shaped around overlap and active-resource lookup patterns

Performance posture today:

- observe path is query-efficient and returns all candidates
- reserve path is correctness-first and more contention-sensitive
- database round trips dominate latency more than Rust request handling

## 11. Error Handling

Errors are normalized into a consistent JSON envelope:

```json
{
  "error": {
    "code": "BOOKING_CONFLICT",
    "message": "The requested slot became unavailable during booking."
  }
}
```

Error categories:

- validation errors
- not found errors
- conflict errors
- internal errors

This is implemented in [error.rs](/home/walias/Projects/unified-service-scheduler-2/src/error.rs).

## 12. Observability

Current observability features:

- HTTP tracing via `TraceLayer`
- request correlation through `x-request-id`
- structured tracing instrumentation on service methods
- generated OpenAPI for discoverability and manual testing

Operationally useful surfaces:

- request latency
- conflict rate on `POST /appointments`
- validation and not-found rates
- connection pool saturation
- database lock/contention behavior

## 13. Deployment Model

The repository currently supports containerized deployment through:

- [Dockerfile](/home/walias/Projects/unified-service-scheduler-2/Dockerfile)

The application expects:

- PostgreSQL to be reachable at startup
- `DATABASE_URL` to be configured
- migrations to run successfully before traffic handling

At startup the service:

- loads config
- connects to the database
- applies migrations
- optionally seeds deterministic data
- starts listening for HTTP traffic

## 14. Scalability Characteristics

### What Scales Well

- stateless API instances behind a load balancer
- high read throughput for availability checks
- parallel booking across different dealerships and different resource sets

### What Does Not Scale Linearly

- hotspot booking traffic on the same technician/bay/time window
- heavy write contention on the same dealership and slot
- booking throughput if every request targets the same constrained resource pool

### Practical Bottlenecks

The primary scaling bottlenecks are:

- PostgreSQL write contention on hot booking intervals
- lock contention during reservation
- the final serialized point where overlapping bookings must be rejected

This is expected. A scarce slot cannot be allocated fully in parallel while preserving correctness.

## 15. Security and Operational Notes

Current security posture is minimal and internal-service oriented.

What exists:

- strict request validation
- normalized error responses that hide raw internal failure details from clients

What does not exist yet:

- authentication and authorization
- rate limiting
- tenant isolation beyond dealership ids in the data model
- audit logging
- secret management abstraction beyond environment variables

## 16. Risks and Future Extensions

The main design risks and obvious future work are:

- add appointment lifecycle states if cancellation or rescheduling is needed
- introduce explicit reservation/hold semantics if UX requires stronger pre-book guarantees
- add authentication and dealer/user authorization
- add metrics and dashboards around booking conflicts and pool saturation
- separate read and write load more aggressively if availability traffic dominates
- revisit customer identity if email proves too weak as the long-term customer key

## 17. Summary

This system is a focused booking service with:

- a clean Axum route-to-service-to-repository architecture
- PostgreSQL-backed overlap correctness
- deterministic assignment of technician and bay
- explicit separation between read-only availability and transactional booking
- lightweight operational tooling through OpenAPI, Docker, and benchmark support

The current design is practical, understandable, and safe under concurrency for its scope. Its main tradeoff is that booking correctness depends on database coordination under contention, which is the right choice for this workload.
