# Unified Service Scheduler Backend

Rust + Axum + PostgreSQL backend implementing the PRD in [unified_service_scheduler_prd.md](/home/walias/Projects/unified-service-scheduler-2/unified_service_scheduler_prd.md).

Additional documentation:

- detailed application runtime flow: [APPLICATION_FLOW.md](/home/walias/Projects/unified-service-scheduler-2/APPLICATION_FLOW.md)
- database schema and constraints: [DATABASE_SCHEMA.md](/home/walias/Projects/unified-service-scheduler-2/DATABASE_SCHEMA.md)
- overall architecture and tradeoffs: [SYSTEM_DESIGN.md](/home/walias/Projects/unified-service-scheduler-2/SYSTEM_DESIGN.md)

## What it implements

- `POST /api/v1/availability/check`
- `POST /api/v1/appointments`
- `GET /api/v1/appointments/{appointment_id}`

The booking flow:

- derives appointment duration from `service_type.duration_minutes`
- checks both qualified technician and service bay availability for the full interval
- re-runs availability inside a transaction
- assigns the lowest ordered technician and bay deterministically
- persists an appointment or fails cleanly

## Configuration

For local non-Docker runs, copy `.env.example` to `.env` and set `DATABASE_URL`.

```bash
DATABASE_URL=postgres://postgres:postgres@localhost:5432/unified_service_scheduler
APP_DATABASE_MAX_CONNECTIONS=10
APP_HOST=0.0.0.0
APP_PORT=3000
RUST_LOG=info,unified_service_scheduler=debug
APP_SEED_ON_START=true
```

## Run

1. Start PostgreSQL.
2. Set `DATABASE_URL`.
3. Run the service:

```bash
cargo run
```

Migrations run automatically on startup. If `APP_SEED_ON_START=true`, deterministic seed data is inserted on startup as well.

The service also exposes a library-backed API explorer:

- `/swagger-ui/` serves Swagger UI
- `/apidoc/openapi.json` serves the generated OpenAPI document

## Docker

Start the full stack with Docker Compose:

```bash
docker compose up --build
```

This starts:

- the app on `http://localhost:3000`
- PostgreSQL on `localhost:5432`

`compose.yml` injects the internal `DATABASE_URL` automatically, so you do not need to provide it yourself when running through Docker Compose. The app container runs migrations on startup.

If you want the standalone image too:

```bash
docker build -t unified-service-scheduler .
```

Running the standalone image directly still requires `DATABASE_URL`.

## Seeded records

When seeding is enabled, these IDs are available:

- dealership: `dealer_001`
- service types: `oil_change`, `full_service`, `tire_rotation`
- technicians: `tech_001`, `tech_002`, `tech_003`
- service bays: `bay_001`, `bay_002`

The seed also creates one existing appointment:

- `apt_seed_001`
- `2099-01-15T09:00:00Z` to `2099-01-15T11:00:00Z`
- technician `tech_001`
- bay `bay_001`

## Example requests

Availability:

```bash
curl -X POST http://localhost:3000/api/v1/availability/check \
  -H 'content-type: application/json' \
  -d '{
    "dealership_id": "dealer_001",
    "service_type_id": "full_service",
    "requested_start_at": "2099-01-15T09:00:00Z"
  }'
```

Create appointment:

```bash
curl -X POST http://localhost:3000/api/v1/appointments \
  -H 'content-type: application/json' \
  -d '{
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
      "vin": "WVWZZZ1JZXW000002",
      "registration_number": "SBA1234X",
      "make": "Toyota",
      "model": "Corolla"
    }
  }'
```

Get appointment:

```bash
curl http://localhost:3000/api/v1/appointments/apt_seed_001
```

## Tests

Unit tests:

```bash
cargo test
```

Database-backed integration tests are designed to run against PostgreSQL when `DATABASE_URL` is set.

## Benchmark

An in-process benchmark binary is available for quick throughput checks against the real Axum router and database path.

If `DATABASE_URL` is not set, the benchmark starts a temporary PostgreSQL container via `testcontainers`. That requires a working Docker daemon.

Availability path:

```bash
cargo run --bin benchmark -- --scenario availability --concurrency 64 --duration-secs 15
```

Create-appointment path with unique future slots:

```bash
cargo run --bin benchmark -- --scenario create --concurrency 32 --duration-secs 15
```

Hotspot booking contention on the same slot:

```bash
cargo run --bin benchmark -- --scenario create-hotspot --concurrency 32 --duration-secs 15
```

Automatic sweep across pool sizes and concurrency levels:

```bash
cargo run --bin benchmark -- \
  --scenario availability \
  --duration-secs 5 \
  --warmup-secs 1 \
  --concurrency-values 8,16,32 \
  --pool-sizes 16,32,64
```

Notes:

- by default the benchmark seeds the deterministic sample data before running; pass `--no-seed` to skip that
- if `DATABASE_URL` is set, the benchmark uses that database; otherwise it starts PostgreSQL with `testcontainers`
- this measures the app in-process, so it excludes TCP and external network overhead
- `create` provisions a dedicated benchmark dealership with enough technicians and bays to support the requested concurrency, so it measures steady-state booking throughput instead of sample-data starvation
- `create-hotspot` is useful for contention behavior, while `availability` and `create` are better for steady-state throughput

## Assumptions

- Customer resolution uses email as the stable unique key.
- Vehicle resolution uses VIN as the stable unique key.
- Existing vehicle ownership conflicts are rejected.
- Only `confirmed` appointments block capacity.
- Timestamps are stored and compared in UTC.
