# Pinned official Rust 1.100.1 slim Debian Bookworm image (multi-arch index digest).
# Build arm64: docker build --platform linux/arm64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:arm64 .
# Build amd64: docker build --platform linux/amd64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:amd64 .
# Run offline:
#   docker run --rm --network=none --platform linux/arm64 axio-cross-arch:arm64 --platform linux/arm64
#   docker run --rm --network=none --platform linux/amd64 axio-cross-arch:amd64 --platform linux/amd64
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc

RUN apt-get update \
    && apt-get install --no-install-recommends -y ca-certificates git python3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /work

COPY Cargo.toml Cargo.lock rust-toolchain.toml /work/
COPY src /work/src
COPY schemas /work/schemas
COPY crates /work/crates
COPY contracts/v1 /work/contracts/v1
COPY examples /work/examples
COPY experiments/cross-arch/run_conformance.py /work/experiments/cross-arch/run_conformance.py

RUN CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/axio-xarch-build \
    cargo build --release --locked --bin axio \
    && cp /tmp/axio-xarch-build/release/axio /usr/local/bin/axio \
    && rustc --version > /usr/local/share/axio-rustc-version.txt \
    && rm -rf /tmp/axio-xarch-build /usr/local/cargo/registry/cache

ENV LC_ALL=C
ENV TZ=UTC

ENTRYPOINT ["python3", "/work/experiments/cross-arch/run_conformance.py", "--axio", "/usr/local/bin/axio", "--repo", "/work", "--network-mode", "none"]
