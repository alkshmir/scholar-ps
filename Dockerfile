# syntax=docker/dockerfile:1

FROM rust:1-bookworm AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

FROM builder AS build-server
ARG TARGETARCH
RUN --mount=type=cache,id=cargo-registry-${TARGETARCH},target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=cargo-git-${TARGETARCH},target=/usr/local/cargo/git,sharing=locked \
    cargo build --release --locked -p scholar-ps-server \
    && strip target/release/scholar-ps-server

FROM builder AS build-cli
ARG TARGETARCH
RUN --mount=type=cache,id=cargo-registry-${TARGETARCH},target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=cargo-git-${TARGETARCH},target=/usr/local/cargo/git,sharing=locked \
    cargo build --release --locked -p scholar-ps-cli \
    && strip target/release/scholar-ps-cli

FROM builder AS build-binaries
ARG TARGETARCH
RUN --mount=type=cache,id=cargo-registry-${TARGETARCH},target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=cargo-git-${TARGETARCH},target=/usr/local/cargo/git,sharing=locked \
    cargo build --release --locked -p scholar-ps-server -p scholar-ps-cli \
    && strip target/release/scholar-ps-server target/release/scholar-ps-cli

FROM scratch AS binaries
COPY --from=build-binaries /app/target/release/scholar-ps-server /scholar-ps-server
COPY --from=build-binaries /app/target/release/scholar-ps-cli /scholar-ps-cli

FROM gcr.io/distroless/cc-debian12:nonroot AS cli
COPY --from=build-cli /app/target/release/scholar-ps-cli /usr/local/bin/scholar-ps-cli
ENTRYPOINT ["/usr/local/bin/scholar-ps-cli"]

FROM gcr.io/distroless/cc-debian12:nonroot AS server
COPY --from=build-server /app/target/release/scholar-ps-server /usr/local/bin/scholar-ps-server
ENV PORT=8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/scholar-ps-server"]
