# Build from the repository root:
#   docker build -f server/Dockerfile -t online-eye-server .
FROM rust:1-slim AS build
WORKDIR /src
# The server shares a few modules with the app.
COPY src-tauri/src/session.rs src-tauri/src/store.rs src-tauri/src/tracker.rs src-tauri/src/
COPY server server
RUN cd server && cargo build --release --locked || (cd server && cargo build --release)

FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/server/target/release/online-eye-server /usr/local/bin/online-eye-server
ENV OE_DATA=/data
WORKDIR /data
VOLUME /data
EXPOSE 8787
ENTRYPOINT ["online-eye-server"]
CMD ["run"]
