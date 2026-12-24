FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p game-server --bin game-server

FROM debian:bookworm-slim
RUN useradd --system --no-create-home larp
COPY --from=build /src/target/release/game-server /usr/local/bin/game-server
USER larp
EXPOSE 7777/udp
ENTRYPOINT ["game-server"]
CMD ["0.0.0.0:7777"]
