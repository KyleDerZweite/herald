FROM docker.io/library/rust:1.100.0-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake build-essential && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY assets assets
COPY src src
RUN cargo build --release --locked -j 3

FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && install -d -o 10001 -g 10001 /data
COPY --from=build /src/target/release/herald /usr/local/bin/herald
ENV HERALD_DB=/data/state.sqlite HERALD_TOKENS=/run/herald
USER 10001:10001
ENTRYPOINT ["herald"]
CMD ["serve"]
