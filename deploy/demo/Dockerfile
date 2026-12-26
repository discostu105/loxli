FROM debian:bookworm-slim AS terminal
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates build-essential cmake pkg-config libjson-c-dev libwebsockets-dev libuv1-dev libssl-dev zlib1g-dev
RUN git clone --depth 1 --branch 1.7.7 https://github.com/tsl0922/ttyd.git /ttyd && \
    cmake -S /ttyd -B /build -DCMAKE_BUILD_TYPE=Release && cmake --build /build -j2

FROM rust:1-bookworm AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends jq
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY crates/ crates/
COPY . .
ENV CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
RUN cargo build --locked --bin loxli && cargo test --locked --bin loxli --no-run --message-format=json > /tmp/tests.json && \
    cp target/debug/loxli /loxli && \
    cp "$(jq -r 'select(.profile.test == true and .target.name == "loxli" and .executable != null) | .executable' /tmp/tests.json)" /web-demo && \
    /web-demo --list --ignored | grep -Fx 'web::tests::demo: test'

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git nginx curl libjson-c5 libwebsockets17 libwebsockets-evlib-uv libuv1 tini && rm -rf /var/lib/apt/lists/*
COPY --from=terminal /build/ttyd /usr/local/bin/
COPY --from=build /loxli /web-demo /usr/local/bin/
COPY --from=build /src/crates/loxone-config/examples/ /src/crates/loxone-config/examples/
COPY deploy/demo/ /opt/demo/
ARG VERSION=local
RUN printf '%s' "$VERSION" > /opt/demo/version
ENV HOME=/tmp LANG=C.UTF-8 PORT=10000
WORKDIR /tmp
USER 1000:1000
RUN ttyd --version && loxli tui --help | grep -q -- --demo && bash /opt/demo/smoke.sh
EXPOSE 10000
ENTRYPOINT ["/usr/bin/tini","-g","--","bash","/opt/demo/start.sh"]
