# Database Schema

This document explains the database schema for the Unified Service Scheduler backend implemented in [0001_init.sql](/home/walias/Projects/unified-service-scheduler-2/migrations/0001_init.sql).

## Purpose

The schema is designed to support three backend responsibilities:

- check whether a requested time window is bookable
- create a confirmed appointment with a technician and bay assignment
- prevent overlapping bookings for the same technician or service bay

The model is intentionally narrow. It only includes the entities required by the PRD and avoids broader dealership platform concerns such as cancellations, rescheduling, billing, inventory, or workforce planning.

## Design Summary

The central table is `appointments`. Each appointment connects:

- one dealership
- one service type
- one technician
- one service bay
- one customer
- one vehicle

The surrounding tables exist to define those references and the booking rules around them.

## Entity Overview

### `dealerships`

Represents a physical service location.

Fields:

- `id`: primary key
- `name`: dealership display name
- `timezone`: dealership timezone metadata
- `is_active`: whether the dealership can accept bookings
- `created_at`: record creation timestamp

Why it exists:

- scopes service types, technicians, and service bays
- allows the API to validate dealership ownership for bookable resources

### `service_types`

Represents a service offering such as an oil change or full service.

Fields:

- `id`: primary key
- `dealership_id`: foreign key to `dealerships`
- `name`: service name
- `duration_minutes`: fixed standard duration for the service
- `is_active`: whether the service type is bookable
- `created_at`: record creation timestamp

Why it exists:

- the duration drives appointment end-time calculation
- dealership ownership ensures a service cannot be booked against the wrong location

Constraint:

- `duration_minutes > 0`

### `technicians`

Represents a workshop technician.

Fields:

- `id`: primary key
- `dealership_id`: foreign key to `dealerships`
- `name`: technician name
- `is_active`: whether the technician is assignable
- `created_at`: record creation timestamp

Why it exists:

- technicians are schedulable resources
- technicians are filtered by dealership and qualification during availability checks

### `technician_qualifications`

Join table between technicians and service types.

Fields:

- `technician_id`: foreign key to `technicians`
- `service_type_id`: foreign key to `service_types`

Primary key:

- composite primary key on `(technician_id, service_type_id)`

Why it exists:

- enforces the business rule that a technician must be qualified for the requested service type

### `service_bays`

Represents a physical workshop bay.

Fields:

- `id`: primary key
- `dealership_id`: foreign key to `dealerships`
- `name`: bay name
- `is_active`: whether the bay is assignable
- `created_at`: record creation timestamp

Why it exists:

- service bays are the second schedulable resource required for every booking

### `customers`

Represents the person associated with a booking.

Fields:

- `id`: primary key
- `first_name`
- `last_name`
- `email`
- `phone`
- `created_at`

Important constraint:

- `email` is unique

Why it exists:

- appointment records must persist customer linkage
- the backend uses email as the reuse key when resolving or creating a customer

### `vehicles`

Represents the vehicle attached to an appointment.

Fields:

- `id`: primary key
- `customer_id`: foreign key to `customers`
- `vin`: unique vehicle identifier
- `registration_number`
- `make`
- `model`
- `created_at`

Important constraint:

- `vin` is unique

Why it exists:

- appointment records must persist vehicle linkage
- the backend uses VIN as the reuse key when resolving or creating a vehicle

### `appointments`

Represents the booking itself.

Fields:

- `id`: primary key
- `dealership_id`: foreign key to `dealerships`
- `service_type_id`: foreign key to `service_types`
- `technician_id`: foreign key to `technicians`
- `service_bay_id`: foreign key to `service_bays`
- `customer_id`: foreign key to `customers`
- `vehicle_id`: foreign key to `vehicles`
- `start_at`: UTC start timestamp
- `end_at`: UTC end timestamp
- `created_at`: UTC creation timestamp

Constraints:

- `end_at > start_at`

Why it exists:

- acts as the system of record for bookings
- stores the final resource assignment and time interval

## Relationships

The schema can be read as the following relationship graph:

```text
dealerships
  ├─< service_types
  ├─< technicians
  └─< service_bays

technicians
  └─< technician_qualifications >─ service_types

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

Operationally:

- a dealership owns the bookable master data
- a technician can perform only the services listed in `technician_qualifications`
- customers and vehicles are linked through `customer_vehicles`
- an appointment binds one vehicle and one customer to one technician and one bay for one time window

## Booking Logic Supported by the Schema

The schema supports the service workflow in this order:

1. Validate that the dealership exists and is active.
2. Validate that the service type exists, is active, and belongs to the dealership.
3. Derive the appointment end time from `service_types.duration_minutes`.
4. Find active technicians in the dealership qualified through `technician_qualifications`.
5. Exclude technicians with overlapping appointments.
6. Find active service bays in the dealership.
7. Exclude service bays with overlapping appointments.
8. Insert the final appointment if both resources are available.

## Overlap Model

Two appointments are considered overlapping when:

```text
requested_start < existing_end
AND
requested_end > existing_start
```

The application uses that logic during availability checks, and the database also enforces it for final writes.

## Concurrency Protection

The schema uses PostgreSQL exclusion constraints to prevent double booking at the database level.

### Technician overlap constraint

`appointments_no_overlapping_technician`

Meaning:

- two appointments cannot overlap for the same `technician_id`

### Service bay overlap constraint

`appointments_no_overlapping_service_bay`

Meaning:

- two appointments cannot overlap for the same `service_bay_id`

Why this matters:

- application-level availability checks are necessary but not sufficient under concurrency
- if two requests race, the database remains the final authority and rejects the losing insert

## Index Strategy

The schema includes indexes for the main query paths:

- `technicians (dealership_id, id) WHERE is_active = TRUE`
- `service_bays (dealership_id, id) WHERE is_active = TRUE`
- `appointments USING gist (dealership_id, tstzrange(start_at, end_at, '[)'))`
- GiST exclusion indexes on technician and bay overlap constraints
- `technician_qualifications (service_type_id, technician_id)`

These support:

- dealership-scoped filtering
- qualification lookups
- overlap checks on existing appointments

## Data Integrity Rules

The schema enforces several integrity rules directly:

- every table has a primary key
- every appointment reference is a foreign key
- service duration must be positive
- appointment end time must be after start time
- customer emails are unique
- vehicle VINs are unique
This means the application does not carry all integrity responsibility by itself. The database is part of the correctness boundary.

## Tradeoffs

The model is intentionally simple:

- there is no cancellation or reschedule history
- customer/vehicle relationships are modeled through `customer_vehicles`
- service durations are fixed, not dynamically computed

These choices keep the backend aligned to the PRD and make the booking path easier to reason about and test.

## Seed Data Mapping

The seed script in [seed.rs](/home/walias/Projects/unified-service-scheduler-2/src/seed.rs) populates this schema with:

- 1 dealership
- 3 service types
- 3 technicians
- technician qualification mappings
- 2 service bays
- 1 customer
- 1 vehicle
- 1 existing appointment

That dataset exists to exercise:

- successful availability checks
- technician conflict scenarios
- successful booking creation
- appointment retrieval
