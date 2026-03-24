# Product Requirements Document (PRD)
## Unified Service Scheduler Backend
**Scenario:** A — Unified Service Scheduler  
**Implementation Target:** Backend only  
**Technology Direction:** Rust + Axum + PostgreSQL  
**Document Version:** 1.0

---

## 1. Document Purpose

This document defines the business requirements, technical requirements, API contract, domain model, data model, validation rules, concurrency approach, observability plan, and testing scope for the **Unified Service Scheduler Backend**.

The objective is to design and build a backend service that satisfies the assessment requirements for Scenario A by enabling a dealership user to:

1. request a service appointment for a vehicle, service type, dealership, and desired time,
2. perform a real-time availability check for both a qualified technician and a service bay for the entire service duration,
3. create a persistent appointment record linking the customer, vehicle, technician, and service bay when booking succeeds.

This PRD is deliberately scoped to the assessment. It avoids adjacent product features that are common in real systems but are not required by the brief.

---

## 2. Product Summary

Dealership service booking is often handled manually or with fragmented tools. The user must mentally coordinate the requested service, workshop capacity, technician skills, and appointment timing. This creates a high risk of human error, delayed confirmation, and invalid bookings.

The Unified Service Scheduler Backend solves that by making booking a deterministic backend workflow:

- accept a structured booking request,
- derive the service duration from the requested service type,
- evaluate technician qualification and availability,
- evaluate service bay availability,
- confirm only if both resource types are simultaneously available,
- persist the confirmed appointment as the source of truth.

This backend is the system of record for workshop appointment booking in the context of the assessment.

---

## 3. Problem Statement

Manual scheduling introduces four recurring failure modes:

1. **Resource mismatch**  
   A booking is accepted without a technician qualified for the requested service.

2. **Capacity conflict**  
   A booking is accepted when no workshop bay is actually available.

3. **Partial validation**  
   A booking checks only start time availability and not the full appointment duration.

4. **Inconsistent state**  
   Customer, vehicle, resource assignment, and appointment confirmation are not recorded in one persistent, auditable record.

The system must eliminate these risks by making booking correctness the primary design constraint.

---

## 4. Product Goal

The product goal is to provide a backend service that can correctly decide whether a requested appointment is bookable and, if so, create a persistent confirmed appointment record.

The service must be strong in four areas:

- **Correctness:** no invalid bookings should be confirmed.
- **Determinism:** the same valid request against the same state should produce a predictable outcome.
- **Atomicity:** booking should succeed fully or fail fully.
- **Testability:** the business logic should be straightforward to verify with automated tests.

---

## 5. Scope

### 5.1 In Scope

The implemented backend must support:

1. **Availability Check API**
   - Accept dealership, service type, and requested start time.
   - Derive appointment duration from service type.
   - Verify the existence of at least one qualified, available technician and at least one available service bay for the full requested interval.
   - Return whether the slot is bookable.

2. **Create Appointment API**
   - Accept dealership, service type, requested start time, customer details, and vehicle details.
   - Re-run availability validation inside a transaction.
   - Create a persistent confirmed appointment with assigned resources if successful.

3. **Get Appointment API**
   - Retrieve the stored appointment by ID.

4. **Persistent Database**
   - Store appointments and supporting domain entities in a relational database.

5. **Business Logic Tests**
   - Validate qualification logic, overlap detection, availability checks, booking behavior, and persistence behavior.

6. **Backend Documentation / Stubbed Client Layer**
   - Provide a clean API contract and usage examples suitable for cURL, Postman, or OpenAPI-based testing.

### 5.2 Out of Scope

The following are intentionally excluded:

- cancellation,
- rescheduling,
- appointment modification,
- customer authentication,
- user roles and permissions,
- notifications,
- payments,
- parts inventory,
- technician shift planning UI,
- advisor-facing dashboards,
- cross-dealership routing,
- optimization heuristics beyond deterministic assignment,
- recommendation or suggestion engines,
- batch import/export features,
- reporting and analytics.

---

## 6. Success Criteria

The backend is considered successful when all of the following are true:

1. A valid request can be evaluated for availability using a REST API.
2. Availability is determined using the **full service duration**, not only the requested start time.
3. Availability requires **both** resource types: technician and service bay.
4. Technician availability is constrained by technician qualification for the service type.
5. A valid appointment request creates a persistent confirmed appointment.
6. An invalid request is rejected with a clear error response.
7. Conflicting bookings are prevented.
8. Tests cover the core business rules and booking flow.
9. The system is implemented with a persistent database and REST API.

---

## 7. User and Business Context

### 7.1 Primary User

**Dealership Service Advisor**

The advisor books appointments on behalf of customers. For the scope of this backend, the user is not modeled as an authenticated actor; they are represented implicitly by API usage.

### 7.2 User Jobs To Be Done

The service advisor needs to:

- determine whether a requested service time is actually bookable,
- avoid promising a slot that the workshop cannot honor,
- confirm a booking quickly,
- ensure the appointment is properly recorded for downstream workshop execution.

### 7.3 Business Outcome

The backend should reduce scheduling mistakes and provide an auditable, dependable source of truth for booked service appointments.

---

## 8. Assumptions

The assessment allows reasonable assumptions where requirements are ambiguous. The following assumptions define the v1 behavior:

1. A service type has a fixed default duration in minutes.
2. A booking belongs to exactly one dealership.
3. A booking requires exactly one technician and one service bay.
4. Technicians are qualified for service types through a static qualification mapping.
5. Appointment availability is determined by existing confirmed appointments.
6. Only `confirmed` appointments block resource availability.
7. A customer and vehicle may be created during booking if they do not already exist.
8. The system automatically assigns resources; the caller does not choose a specific technician or service bay.
9. All persisted timestamps are stored in UTC.
10. Requested start times are provided in ISO 8601 format with timezone information.
11. Each service bay can service one vehicle at a time.
12. Each technician can work one appointment at a time.
13. Service duration is not adjusted dynamically for technician skill level or vehicle complexity.
14. The service type selected by the caller already implies the standard duration needed for availability checking.
15. Seed data is acceptable for dealership, service type, technician, and service bay master records.

---

## 9. Product Principles

The system should be built according to these product principles:

1. **Correctness over convenience**  
   It is better to reject a request than create an invalid booking.

2. **Single source of truth**  
   Once confirmed, the appointment record is authoritative.

3. **Explicit domain rules**  
   Scheduling logic must live in code that is easy to reason about and test.

4. **Deterministic behavior**  
   Selection logic should be predictable, not arbitrary.

5. **Atomic booking**  
   Resource assignment and appointment creation should happen together or not at all.

---

## 10. Functional Requirements

### FR-1: Check Availability
The system shall expose an API that accepts:
- `dealership_id`
- `service_type_id`
- `requested_start_at`

The system shall:
- validate the request,
- load the referenced dealership and service type,
- calculate the appointment end time,
- identify qualified technicians at the dealership for the service type,
- determine whether at least one qualified technician is available for the full interval,
- determine whether at least one service bay is available for the full interval,
- return whether the slot is available.

### FR-2: Create Appointment
The system shall expose an API that accepts:
- `dealership_id`
- `service_type_id`
- `requested_start_at`
- customer details
- vehicle details

The system shall:
- validate the request,
- resolve or create the customer,
- resolve or create the vehicle,
- re-check resource availability inside a database transaction,
- assign a technician and service bay,
- persist a confirmed appointment record,
- return the created appointment.

### FR-3: Retrieve Appointment
The system shall expose an API that accepts an appointment ID and returns the persisted appointment.

### FR-4: Validate Full Duration
The system shall evaluate booking conflicts over the entire interval from `requested_start_at` through `requested_end_at`, where `requested_end_at` is derived from the service type duration.

### FR-5: Enforce Technician Qualification
The system shall ensure that only technicians qualified for the requested service type are eligible for assignment.

### FR-6: Prevent Double Booking
The system shall prevent a technician or service bay from being assigned to overlapping appointments.

### FR-7: Persist Core Booking Data
The appointment record shall persist the following relationships:
- customer,
- vehicle,
- dealership,
- service type,
- technician,
- service bay,
- start time,
- end time,
- appointment status.

### FR-8: Return Clear Errors
The system shall return stable, structured error responses for validation failures, missing references, unavailability, and booking conflicts.

---

## 11. User Flows

### 11.1 Availability Check Flow

1. User submits dealership, service type, and requested start time.
2. Backend validates the request.
3. Backend retrieves dealership and service type.
4. Backend calculates end time based on service duration.
5. Backend finds all active technicians in the dealership qualified for the service type.
6. Backend removes technicians with overlapping appointments.
7. Backend finds all active service bays in the dealership.
8. Backend removes service bays with overlapping appointments.
9. Backend returns whether at least one technician and at least one bay remain available.

### 11.2 Appointment Creation Flow

1. User submits booking request including customer and vehicle details.
2. Backend validates the request body.
3. Backend loads dealership and service type.
4. Backend calculates end time.
5. Backend resolves or creates the customer.
6. Backend resolves or creates the vehicle.
7. Backend enters a transaction.
8. Backend re-runs technician and service bay availability checks inside the transaction.
9. Backend selects one technician and one bay deterministically.
10. Backend inserts the appointment record.
11. Backend commits the transaction.
12. Backend returns the confirmed appointment.

### 11.3 Appointment Retrieval Flow

1. User requests an appointment by ID.
2. Backend loads the record.
3. Backend returns the stored appointment or a not-found response.

---

## 12. Domain Glossary

### Dealership
A physical service location where appointments are booked and fulfilled.

### Service Type
A predefined workshop service offering, such as oil change or full service, with an associated default duration.

### Technician
A workshop employee who can perform specific service types.

### Technician Qualification
A mapping between a technician and a service type indicating that the technician is eligible to perform that service.

### Service Bay
A physical service workspace where a vehicle can be serviced.

### Customer
The person on whose behalf the appointment is booked.

### Vehicle
The vehicle associated with the appointment.

### Appointment
The persisted record representing a confirmed booking of a customer and vehicle into a specific service slot using an assigned technician and service bay.

---

## 13. Business Rules

### BR-1: Appointment Duration
The duration of an appointment is derived from the selected service type.

### BR-2: Technician Qualification
A technician can only be considered for assignment if they:
- belong to the selected dealership,
- are active,
- are qualified for the requested service type.

### BR-3: Service Bay Eligibility
A service bay can only be considered for assignment if it:
- belongs to the selected dealership,
- is active.

### BR-4: Overlap Definition
Two appointments overlap if:

```text
requested_start < existing_end
AND
requested_end > existing_start
```

This rule applies separately to technician capacity and service bay capacity.

### BR-5: Full Window Availability
Availability must hold for the entire interval, not just at the requested start.

### BR-6: Both Resources Required
A booking is possible only when:
- at least one qualified technician is available for the full interval, and
- at least one service bay is available for the full interval.

### BR-7: Booking Atomicity
A confirmed booking must assign both resources and create the appointment in a single transaction.

### BR-8: Past Start Times Rejected
Appointments cannot be created for a start time in the past relative to the system clock.

### BR-9: Service Type Ownership
The selected service type must belong to the selected dealership.

### BR-10: Vehicle Ownership Consistency
If a vehicle already exists, the customer relationship must remain consistent.

### BR-11: Deterministic Assignment
When multiple technicians or bays are eligible, the system must choose the lowest ordered candidate to keep behavior stable and testable.

### BR-12: Confirmed Appointments Block Capacity
Only appointments in `confirmed` status block scheduling capacity in v1.

---

## 14. API Requirements

### 14.1 API Style
The backend shall expose JSON-based REST APIs.

### 14.2 Base Path
`/api/v1`

### 14.3 Endpoints

#### 1. Check Availability
`POST /api/v1/availability/check`

#### 2. Create Appointment
`POST /api/v1/appointments`

#### 3. Get Appointment
`GET /api/v1/appointments/{appointment_id}`

No additional public endpoints are required for the assessment.

---

## 15. API Contract

## 15.1 Check Availability

### Request
```json
{
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "requested_start_at": "2026-03-25T09:00:00Z"
}
```

### Success Response
```json
{
  "available": true,
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "start_at": "2026-03-25T09:00:00Z",
  "end_at": "2026-03-25T11:00:00Z"
}
```

### Unavailable Response
```json
{
  "available": false,
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "start_at": "2026-03-25T09:00:00Z",
  "end_at": "2026-03-25T11:00:00Z",
  "reason": "NO_TECHNICIAN_AVAILABLE"
}
```

### Notes
- `reason` must be one of the domain error codes.
- If both technician and bay are unavailable, the system may return the first blocking reason encountered, provided the behavior is documented and stable.

---

## 15.2 Create Appointment

### Request
```json
{
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "requested_start_at": "2026-03-25T09:00:00Z",
  "customer": {
    "first_name": "Alex",
    "last_name": "Morgan",
    "email": "alex@example.com",
    "phone": "+6599999999"
  },
  "vehicle": {
    "vin": "WVWZZZ1JZXW000001",
    "registration_number": "SBA1234X",
    "make": "Toyota",
    "model": "Corolla"
  }
}
```

### Success Response
```json
{
  "appointment_id": "apt_123",
  "status": "confirmed",
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "technician_id": "tech_001",
  "service_bay_id": "bay_001",
  "customer_id": "cust_001",
  "vehicle_id": "veh_001",
  "start_at": "2026-03-25T09:00:00Z",
  "end_at": "2026-03-25T11:00:00Z",
  "created_at": "2026-03-21T15:00:00Z"
}
```

### Error Cases
- invalid request body,
- dealership not found,
- service type not found,
- service type not valid for dealership,
- start time is in the past,
- no qualified technician available,
- no service bay available,
- booking conflict at transaction time,
- unexpected internal failure.

---

## 15.3 Get Appointment

### Response
```json
{
  "appointment_id": "apt_123",
  "status": "confirmed",
  "dealership_id": "dealer_001",
  "service_type_id": "full_service",
  "technician_id": "tech_001",
  "service_bay_id": "bay_001",
  "customer_id": "cust_001",
  "vehicle_id": "veh_001",
  "start_at": "2026-03-25T09:00:00Z",
  "end_at": "2026-03-25T11:00:00Z",
  "created_at": "2026-03-21T15:00:00Z"
}
```

---

## 16. HTTP Status Codes

### `200 OK`
Returned for successful availability checks and appointment retrieval.

### `201 Created`
Returned when an appointment is created successfully.

### `400 Bad Request`
Returned when the JSON body is malformed or structurally invalid.

### `404 Not Found`
Returned when a referenced dealership, service type, or appointment does not exist.

### `409 Conflict`
Returned when booking cannot be completed because of resource unavailability or a transactional conflict.

### `422 Unprocessable Entity`
Returned when the request is syntactically valid but violates a business rule, such as a past start time.

### `500 Internal Server Error`
Returned for unexpected unhandled failures.

---

## 17. Error Model

All failures shall return a stable envelope.

```json
{
  "error": {
    "code": "NO_SERVICE_BAY_AVAILABLE",
    "message": "No service bay is available for the requested time window."
  }
}
```

### Error Codes
- `VALIDATION_ERROR`
- `DEALERSHIP_NOT_FOUND`
- `SERVICE_TYPE_NOT_FOUND`
- `SERVICE_TYPE_INVALID_FOR_DEALERSHIP`
- `INVALID_START_TIME`
- `NO_TECHNICIAN_AVAILABLE`
- `NO_SERVICE_BAY_AVAILABLE`
- `BOOKING_CONFLICT`
- `APPOINTMENT_NOT_FOUND`
- `INTERNAL_ERROR`

### Error Handling Principles
- Domain failures must not leak SQL or infrastructure details.
- Similar failures must always map to the same error code.
- Error messages should be user-readable.

---

## 18. Data Model

## 18.1 Dealership
- `id`
- `name`
- `timezone`
- `is_active`
- `created_at`

## 18.2 ServiceType
- `id`
- `dealership_id`
- `name`
- `duration_minutes`
- `is_active`
- `created_at`

## 18.3 Technician
- `id`
- `dealership_id`
- `name`
- `is_active`
- `created_at`

## 18.4 TechnicianQualification
- `technician_id`
- `service_type_id`
- composite primary key (`technician_id`, `service_type_id`)

## 18.5 ServiceBay
- `id`
- `dealership_id`
- `name`
- `is_active`
- `created_at`

## 18.6 Customer
- `id`
- `first_name`
- `last_name`
- `email`
- `phone`
- `created_at`

## 18.7 Vehicle
- `id`
- `customer_id`
- `vin`
- `registration_number`
- `make`
- `model`
- `created_at`

## 18.8 Appointment
- `id`
- `dealership_id`
- `service_type_id`
- `technician_id`
- `service_bay_id`
- `customer_id`
- `vehicle_id`
- `status`
- `start_at`
- `end_at`
- `created_at`

---

## 19. Database Design Requirements

### 19.1 Database Choice
The persistent store shall be PostgreSQL.

### 19.2 Schema Requirements
The schema must support:
- referential integrity,
- uniqueness guarantees,
- transaction safety,
- predictable query performance for availability checks.

### 19.3 Required Constraints
- primary keys on every table,
- foreign keys for all relationships,
- unique constraint on `vehicle.vin`,
- `service_type.duration_minutes > 0`,
- `appointment.end_at > appointment.start_at`,
- non-null foreign keys on appointment relationships,
- non-null `status`, `start_at`, `end_at`, `created_at`.

### 19.4 Recommended Indexes
- index on `technician(dealership_id, is_active)`
- index on `service_bay(dealership_id, is_active)`
- index on `service_type(dealership_id, is_active)`
- index on `appointment(technician_id, start_at, end_at)`
- index on `appointment(service_bay_id, start_at, end_at)`
- index on `appointment(dealership_id, start_at)`
- index on `technician_qualification(service_type_id, technician_id)`

These indexes support the core query paths used during booking.

---

## 20. Availability Logic

### 20.1 Inputs
- dealership
- service type
- requested start time

### 20.2 Derived Value
- end time = start time + duration from service type

### 20.3 Technician Availability Query Intent
The system must identify technicians who:
- belong to the dealership,
- are active,
- are qualified for the service type,
- do not have any overlapping confirmed appointments in the requested interval.

### 20.4 Service Bay Availability Query Intent
The system must identify service bays that:
- belong to the dealership,
- are active,
- do not have any overlapping confirmed appointments in the requested interval.

### 20.5 Availability Decision
A slot is available if and only if:
- the technician candidate set is non-empty,
- the service bay candidate set is non-empty.

### 20.6 Response Semantics
The availability endpoint is an informational API and does not reserve capacity. Therefore:
- a positive availability check does not guarantee later booking success,
- the booking API must still re-run the same logic transactionally.

---

## 21. Resource Assignment Strategy

When multiple technicians or service bays are available, the system shall assign resources deterministically.

### Technician Selection Rule
Select the eligible technician with the lowest stable ordering key.

### Service Bay Selection Rule
Select the eligible bay with the lowest stable ordering key.

### Stable Ordering Choice
Use the primary identifier or an explicit numeric sort key.

### Reason for Deterministic Selection
This keeps behavior:
- predictable for the reviewer,
- easier to test,
- easier to explain in the design document.

---

## 22. Concurrency and Transaction Requirements

Concurrency is one of the most important technical concerns in this system.

A simple non-transactional implementation can pass an availability check and still create conflicting appointments under simultaneous requests. The system must therefore ensure that the final resource check and appointment creation happen atomically.

### 22.1 Required Transactional Behavior
The appointment creation workflow shall:

1. start a database transaction,
2. load and validate referenced records as needed,
3. resolve customer and vehicle,
4. re-run resource eligibility and overlap checks inside the transaction,
5. select one technician and one bay,
6. insert the appointment,
7. commit the transaction.

### 22.2 Conflict Handling
If a concurrent request causes the selected technician or service bay to become unavailable before commit, the request must fail cleanly with a conflict error.

### 22.3 Minimum Acceptable Approach
For the assessment, an acceptable implementation is:
- transaction-bound re-check,
- deterministic resource selection,
- final insert only if no overlap exists for selected resources.

### 22.4 Design Goal
The system should guarantee that no two confirmed appointments can overlap for the same technician or the same service bay.

---

## 23. Validation Rules

### 23.1 Request Validation
The system shall validate:
- required fields are present,
- fields have correct types,
- timestamps are valid ISO 8601,
- customer object is present on appointment creation,
- vehicle object is present on appointment creation.

### 23.2 Domain Validation
The system shall validate:
- dealership exists,
- dealership is active,
- service type exists,
- service type is active,
- service type belongs to dealership,
- requested start time is in the future,
- service duration is positive,
- vehicle VIN is syntactically valid enough for the chosen schema policy,
- vehicle-customer relationship is consistent if the vehicle already exists.

### 23.3 Persistence Validation
The system shall rely on database constraints for final integrity enforcement in addition to application-layer validation.

---

## 24. Rust + Axum Technical Design

### 24.1 Technology Stack
- **Rust** for implementation language
- **Axum** for HTTP routing and request handling
- **Tokio** for async runtime
- **SQLx** for database access and compile-time query checking where practical
- **PostgreSQL** for persistence
- **Serde** for JSON serialization/deserialization
- **Tracing** for structured logging and request instrumentation
- **tower-http** for HTTP middleware
- **thiserror** for typed domain and application errors
- **uuid** for entity identifiers
- **chrono** or **time** for timestamp handling

### 24.2 Why This Stack Fits the Problem
- Rust provides strong type safety and explicit error handling.
- Axum encourages clean separation between handlers and domain logic.
- SQLx keeps data access explicit and testable.
- PostgreSQL provides transactional guarantees needed for scheduling correctness.
- Tracing provides a clean path for observability, which is an explicit evaluation area.

---

## 25. Proposed Service Architecture

```text
Client (cURL / Postman / OpenAPI)
            |
            v
        Axum Router
            |
            v
         Handlers
            |
            v
      Application Services
            |
   ---------------------------
   |            |            |
   v            v            v
Repositories  Validators  Domain Rules
   |
   v
PostgreSQL
```

### 25.1 Handlers
Responsibilities:
- parse and validate transport-level inputs,
- call application services,
- convert service results into HTTP responses,
- map typed errors to status codes.

### 25.2 Application Services
Responsibilities:
- coordinate business workflows,
- calculate time windows,
- perform availability checks,
- manage transactions,
- resolve customer and vehicle,
- create appointments.

### 25.3 Repositories
Responsibilities:
- fetch and persist domain records,
- expose small query-oriented interfaces,
- contain SQL but not business rules.

### 25.4 Domain Logic
Responsibilities:
- overlap rule,
- candidate filtering,
- deterministic selection,
- appointment invariants.

### 25.5 Middleware
Responsibilities:
- request IDs,
- tracing,
- error boundary behavior,
- optional timeout and compression if desired.

---

## 26. Suggested Project Structure

```text
src/
  main.rs
  app.rs
  config.rs
  state.rs
  routes/
    mod.rs
    availability.rs
    appointments.rs
  handlers/
    check_availability.rs
    create_appointment.rs
    get_appointment.rs
  services/
    availability_service.rs
    appointment_service.rs
  domain/
    mod.rs
    appointment.rs
    availability.rs
    overlap.rs
  repositories/
    mod.rs
    dealerships.rs
    service_types.rs
    technicians.rs
    service_bays.rs
    customers.rs
    vehicles.rs
    appointments.rs
  models/
    api.rs
    db.rs
  errors/
    api_error.rs
    domain_error.rs
  middleware/
    request_id.rs
  db/
    pool.rs
migrations/
tests/
  integration/
```

This structure keeps transport, service orchestration, domain rules, and persistence responsibilities distinct.

---

## 27. Sequence of Operations

### 27.1 Availability Check Sequence

```text
Client
  -> Handler
  -> AvailabilityService
  -> ServiceTypeRepository
  -> TechnicianRepository
  -> ServiceBayRepository
  -> Domain availability decision
  -> Handler response
```

### 27.2 Appointment Creation Sequence

```text
Client
  -> Handler
  -> AppointmentService
  -> validate request
  -> load dealership/service type
  -> resolve customer
  -> resolve vehicle
  -> begin transaction
  -> check technician availability
  -> check bay availability
  -> choose technician and bay
  -> insert appointment
  -> commit transaction
  -> Handler response
```

---

## 28. Query Behavior Expectations

### 28.1 Technician Candidate Query
The implementation should retrieve technicians filtered by:
- dealership,
- active status,
- qualification for service type,
- absence of overlapping confirmed appointments.

### 28.2 Service Bay Candidate Query
The implementation should retrieve service bays filtered by:
- dealership,
- active status,
- absence of overlapping confirmed appointments.

### 28.3 Overlap Filtering
Overlap checks should only consider appointments in `confirmed` status.

### 28.4 Booking Retrieval Query
The appointment retrieval endpoint should join the appointment table to return the persisted relationship data or return a focused record shape that contains the core IDs and timestamps.

---

## 29. Response Model Design

The public API should favor stable, explicit response objects over dynamically shaped payloads.

### Availability Response Fields
- `available`
- `dealership_id`
- `service_type_id`
- `start_at`
- `end_at`
- optional `reason`

### Appointment Response Fields
- `appointment_id`
- `status`
- `dealership_id`
- `service_type_id`
- `technician_id`
- `service_bay_id`
- `customer_id`
- `vehicle_id`
- `start_at`
- `end_at`
- `created_at`

This keeps the API focused and avoids unnecessary UI-oriented enrichment not required by the brief.

---

## 30. Time Handling Requirements

Time correctness is a critical technical concern.

### Rules
- The request must include a timezone-aware timestamp.
- Timestamps shall be persisted in UTC.
- Duration calculations shall use service type minutes.
- Overlap checks shall use UTC-normalized timestamps.

### Design Rationale
Using UTC storage simplifies conflict detection and prevents ambiguous time arithmetic.

---

## 31. Customer and Vehicle Resolution Policy

Because the scenario requires the confirmed appointment to associate customer and vehicle, the booking flow must ensure both exist.

### Customer Resolution
- If a matching customer exists by a chosen unique field such as email, reuse the record.
- Otherwise create a new customer.

### Vehicle Resolution
- If a vehicle exists by VIN, reuse it.
- Otherwise create it.

### Relationship Enforcement
- If an existing vehicle is already linked to a different customer in a way that violates the chosen ownership rule, reject the request.

### Implementation Note
The exact matching strategy should be documented in the README and kept simple.

---

## 32. Status Model

For this assessment, appointment status shall be minimal.

### Allowed Statuses
- `confirmed`

This keeps the implementation aligned to the scenario while still leaving room for extension later without expanding the current scope.

---

## 33. Non-Functional Requirements

### 33.1 Reliability
- Appointment creation must be atomic.
- Partial writes are not allowed.
- Booking conflicts must fail cleanly.

### 33.2 Performance
- Availability checks should complete efficiently on the seeded data set.
- SQL queries must be indexed around the booking path.
- The implementation should avoid loading unnecessary records into memory.

### 33.3 Maintainability
- Keep HTTP concerns separate from domain logic.
- Use typed request and response DTOs.
- Centralize domain error definitions.
- Keep repository interfaces small and specific.

### 33.4 Scalability
For the assessment, scalability is mostly a design concern rather than a traffic target. The code structure should make it straightforward to evolve the service without rewriting the core booking workflow.

### 33.5 Observability
The service must emit enough telemetry to understand requests, booking failures, and conflict behavior.

---

## 34. Observability Strategy

The assessment explicitly asks for an observability strategy, so the implementation and documentation should include one.

### 34.1 Logging
Use structured logs with:
- request ID,
- route name,
- outcome,
- relevant entity identifiers,
- duration,
- error code on failure.

### 34.2 Metrics
At minimum, define the following metrics conceptually, even if only partially implemented:
- total availability checks,
- total appointment create requests,
- successful bookings,
- booking conflicts,
- validation failures,
- not-found responses,
- request latency.

### 34.3 Tracing
Instrument the booking path so the following spans are visible in logs or traces:
- request handling,
- availability evaluation,
- transaction begin/commit,
- appointment insert.

### 34.4 Operational Usefulness
This telemetry should make it easy to answer:
- why a booking failed,
- whether failures are business-rule failures or infrastructure failures,
- whether latency is concentrated in database queries.

---

## 35. Security and Safety Requirements

Authentication is out of scope, but the backend still needs baseline safeguards.

### Requirements
- validate all inputs,
- avoid logging raw sensitive personal data where unnecessary,
- use parameterized SQL through SQLx,
- keep secrets in environment variables,
- return sanitized errors,
- do not expose internal stack traces in API responses.

---

## 36. Testing Strategy

The repository must include a suite of tests that validates the core business logic.

### 36.1 Unit Tests
Unit tests should cover:
- end-time calculation from service duration,
- overlap detection,
- deterministic selection,
- technician qualification filtering,
- validation of past timestamps.

### 36.2 Integration Tests
Integration tests should cover:
- successful availability check,
- unavailable because no qualified technician,
- unavailable because no service bay,
- successful appointment creation,
- failed appointment creation because of overlapping technician booking,
- failed appointment creation because of overlapping service bay booking,
- successful appointment retrieval,
- not-found retrieval.

### 36.3 Concurrency Test
At least one test should simulate concurrent booking attempts for the same slot and verify that conflicting bookings are not both confirmed.

### 36.4 Database-Backed Testing
Because booking correctness depends on SQL queries and transactions, integration tests should exercise the real database path rather than only mocking repositories.

---

## 37. Seed Data Requirements

A small deterministic seed data set is sufficient.

### Required Seed Records
- 1 dealership,
- 2 or 3 service types with durations,
- 3 technicians with different qualifications,
- 2 service bays,
- 1 or 2 existing appointments.

### Purpose of Seed Data
The seeded data should allow the reviewer to demonstrate:
- a successful availability check,
- a successful booking,
- a technician-unavailable scenario,
- a service-bay-unavailable scenario.

---

## 38. API Documentation Requirements

Because the frontend is stubbed, the backend must be easy to exercise manually.

The repository documentation shall include:
- how to run the service,
- how to apply migrations,
- how to seed data,
- how to run tests,
- example cURL commands for all public endpoints,
- a short explanation of the domain assumptions.

An OpenAPI spec may be included, but the core requirement is that the client layer is sufficiently stubbed for evaluation.

---

## 39. Acceptance Criteria

The implementation is accepted when all of the following are true:

1. The backend exposes a REST API for checking availability.
2. The availability API checks both service bay and qualified technician availability for the entire service duration.
3. The backend exposes a REST API for creating appointments.
4. The booking API re-validates availability before creating the appointment.
5. A successful booking creates a persistent appointment record associating the customer, vehicle, technician, and service bay.
6. The backend exposes a REST API for retrieving an appointment by ID.
7. Invalid or conflicting requests return structured error responses.
8. A persistent database is used.
9. A suite of tests validates the core business logic.
10. The codebase and README make the service easy to run, test, and review.

---

## 40. Risks and Design Controls

### Risk 1: Race Conditions During Booking
**Control:** re-check availability inside a transaction before insert.

### Risk 2: Incorrect Overlap Logic
**Control:** isolate overlap logic into a small domain function with unit tests.

### Risk 3: Hidden Complexity in Customer/Vehicle Resolution
**Control:** keep matching policy simple and explicit.

### Risk 4: Bloated Scope
**Control:** implement only the three required endpoints and only the data required to support them.

### Risk 5: Unclear Failure Reasons
**Control:** use stable error codes and structured logging.

---

## 41. Deliverable Mapping

### System Design Document
This PRD provides the business and technical detail that should feed the separate system design document.

### Backend Implementation
The implemented backend should map directly to the APIs, entities, and rules defined here.

### README
The README should summarize:
- setup,
- API usage,
- test execution,
- assumptions,
- AI collaboration narrative.

---

## 42. Final Implementation Scope Summary

To stay exactly on brief, the backend will implement only:

- `POST /api/v1/availability/check`
- `POST /api/v1/appointments`
- `GET /api/v1/appointments/{appointment_id}`

The backend will include:
- Rust + Axum service,
- PostgreSQL persistence,
- SQL migrations,
- seed data,
- structured error handling,
- business logic tests,
- API usage examples.

That scope is sufficient to demonstrate the complete scenario requirements without drifting into adjacent product areas.

