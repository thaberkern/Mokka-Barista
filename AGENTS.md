# Mokka Barista

Rust file server inspired by OpenCloud, packaged and operated with Docker Compose.
See `ARCHITECTURE.md` for ADRs, `PLAN.md` for the implementation roadmap, and `CHANGELOG.md` for per-component release history.

## Workspace & Component Boundaries

All Rust components live in a single Cargo workspace (`Cargo.toml` at repo root). Every Cargo package is prefixed with `mokkabarista-` and shares `mokkabarista-core`:

- `crates/core` (`mokkabarista-core`): shared domain models and OpenCloud-compatible protocol types.
- `crates/boiler` (`mokkabarista-boiler`): main backend server (API & file-transfer).
- `crates/crema` (`mokkabarista-crema`): Web-UI service, separate from `boiler`.
- `crates/ristretto` (`mokkabarista-ristretto`): thumbnailer facade/cache service backed by the internal `imagor` (`shumc/imagor`) container.
- `crates/cupping` (`mokkabarista-cupping`): full-text search service.
- `crates/drip` (`mokkabarista-drip`): desktop sync client binary. **Not** part of `compose.yaml`; communicates with `boiler` over the file-transfer protocol.

## Versioning

- **One shared SemVer version** (ADR-006): the version lives only in `[workspace.package]` of the root `Cargo.toml`; every crate uses `version.workspace = true`. When bumping it, add one entry `## [<version>] - <date>` to `CHANGELOG.md`, prefixing each item with the affected component in bold (e.g. `**crema**:`). Release tags are `v<version>`.

## Specs

- Feature specifications live in `specs/` and are named with a zero-padded 3-digit sequential number before the slug: `specs/<NNN>-<name>.md` (e.g., `specs/001-inhaltsindexierung.md`, matching `ADR-001` numbering in `ARCHITECTURE.md`).
- Start each spec's heading with `# Spec <NNN>: <Title>` and write specs in German.

## Protocol & Compatibility

- **OpenCloud file-transfer compatibility**: Design and verify file-transfer endpoints and semantics in `mokkabarista-core` / `mokkabarista-boiler` / `mokkabarista-drip` to remain protocol-compatible with OpenCloud rather than inventing custom transfer protocols.

## Commands & Delivery

- Build/test a single crate: `cargo test -p <crate>` (e.g., `mokkabarista-core`, `mokkabarista-boiler`, `mokkabarista-crema`, `mokkabarista-drip`, `mokkabarista-ristretto`, `mokkabarista-cupping`).
- Build and run the server stack: `docker compose up --build` (builds `boiler`, `crema`, `ristretto`, `cupping` via the shared parameterized `Dockerfile` using `ARG CRATE`, plus `imagor`).
- Validate Compose config: `docker compose config --quiet`.
- Run Compose smoke checks (against a running stack): `./scripts/smoke_compose.sh`.
- **Environment note**: Local `rustc`/`cargo` may not be installed in the host container; verify `which cargo` before running host Cargo commands, or build via `docker compose`.
