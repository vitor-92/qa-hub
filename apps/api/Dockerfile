# syntax=docker/dockerfile:1
# Build context is the repository root:
#   docker build -f apps/api/Dockerfile -t qa-hub-api .

# cargo-chef splits dependency compilation into its own layer, so changing
# application code does not rebuild every crate.
FROM lukemathwalker/cargo-chef:latest-rust-1-slim-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
# Queries are checked against the committed .sqlx metadata, so the image
# builds without a database.
ENV SQLX_OFFLINE=true
RUN cargo build --release --bin qa-hub-api

# Distroless: no shell and no package manager in the final image, and it runs
# as an unprivileged user.
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
COPY --from=builder /app/target/release/qa-hub-api /usr/local/bin/qa-hub-api
ENV API_HOST=0.0.0.0 \
    API_PORT=4000 \
    LOG_FORMAT=json
EXPOSE 4000
ENTRYPOINT ["/usr/local/bin/qa-hub-api"]
