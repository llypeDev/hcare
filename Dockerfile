# One image: the Rust API, which also serves the built panel from STATIC_DIR.
FROM node:24-alpine AS web
WORKDIR /web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN npm ci
COPY apps/web ./
RUN npm run build

FROM rust:1-bookworm AS api
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY apps/api apps/api
RUN cargo build --release --locked -p homecare-api

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 homecare
COPY --from=api /src/target/release/homecare-api /usr/local/bin/homecare-api
COPY --from=web /web/dist /srv/web
# DATABASE_URL comes from the deployment environment. The WhatsApp variables are optional.
ENV API_ADDR=0.0.0.0:3001 STATIC_DIR=/srv/web COOKIE_SECURE=true
USER homecare
EXPOSE 3001
CMD ["homecare-api"]
