# syntax=docker/dockerfile:1
FROM rust:1.101-slim-trixie AS source
WORKDIR /app
# Compiling the framework is memory-hungry, so parallel jobs are limited by default.
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS
COPY Cargo.toml Cargo.lock ./

FROM source AS test
# Compile the dependencies alone first, so a change to the application doesn't rebuild them.
RUN mkdir src && touch src/lib.rs && echo 'fn main() {}' > src/main.rs && cargo test --locked --no-run
COPY . .
RUN touch src/lib.rs src/main.rs && cargo test --locked --no-run
CMD ["cargo", "test", "--locked"]

FROM source AS build
RUN mkdir src && touch src/lib.rs && echo 'fn main() {}' > src/main.rs && cargo build --locked --release
COPY . .
RUN touch src/lib.rs src/main.rs && cargo build --locked --release

FROM debian:trixie-slim AS app
RUN useradd --uid 1000 --create-home app
WORKDIR /app
COPY --from=build /app/target/release/csv-importer /usr/local/bin/csv-importer
COPY resources ./resources
COPY public ./public
COPY samples ./samples
COPY docker-entrypoint.sh /usr/local/bin/
RUN chmod +x /usr/local/bin/docker-entrypoint.sh && mkdir -p storage/app storage/logs && chown -R app:app storage
USER app
ENV APP_BASE_PATH=/app SERVER_HOST=0.0.0.0 SERVER_PORT=8000
ENTRYPOINT ["docker-entrypoint.sh"]
EXPOSE 8000
