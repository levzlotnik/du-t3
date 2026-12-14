# syntax=docker/dockerfile:1

FROM debian:bookworm-slim AS base

ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential \
      ca-certificates \
      curl \
      git \
      libssl-dev \
      pkg-config \
      python3 \
    && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y \
      --profile minimal \
      --default-toolchain 1.99.1 \
      --component rustc-dev \
      --component rust-src \
      --component clippy \
      --component rustfmt \
    && chmod -R a+rX "$RUSTUP_HOME" "$CARGO_HOME"

# ---------------------------------------------------------------------------
# Stage 2: Build cargo-du-t3 and assemble offline vendor of public crates only
# ---------------------------------------------------------------------------
FROM base AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY examples ./examples
COPY docker/coder/vendor.py ./docker/coder/vendor.py

RUN mkdir -p /out \
    && RUSTC_BOOTSTRAP=1 cargo build --release \
         -p du-t3-driver --features driver --bin cargo-du-t3 \
    && cp target/release/cargo-du-t3 /out/cargo-du-t3 \
    && python3 docker/coder/vendor.py

# ---------------------------------------------------------------------------
# Stage 3: Minimal isolated userspace runtime (zero crates/driver/corpus/git)
# ---------------------------------------------------------------------------
FROM base AS runtime

RUN curl -fsSL https://opencode.ai/v2/install | bash \
    && cp /root/.opencode/bin/opencode /usr/local/bin/opencode \
    && chmod 0755 /usr/local/bin/opencode \
    && rm -rf /root/.opencode \
    && opencode --version

COPY --from=builder /out/cargo-du-t3 /usr/local/bin/cargo-du-t3
COPY --from=builder /out/vendor /opt/du-t3-vendor
RUN chmod 0755 /usr/local/bin/cargo-du-t3 \
    && chmod -R a+rX /opt/du-t3-vendor

RUN cat > "$CARGO_HOME/config.toml" <<'EOF'
[net]
offline = true

[source.crates-io]
replace-with = "du-t3-vendor"

[source.du-t3-vendor]
directory = "/opt/du-t3-vendor"
EOF

COPY docs/01-getting-started /opt/du-t3-docs/01-getting-started
COPY docs/02-language /opt/du-t3-docs/02-language
COPY docs/03-patterns-and-examples /opt/du-t3-docs/03-patterns-and-examples
COPY docs/04-tooling /opt/du-t3-docs/04-tooling
COPY README.md /opt/du-t3-docs/README.md
RUN chmod -R a+rX /opt/du-t3-docs

RUN mkdir -p /opt/du-t3-template/.agents/skills/du-t3 /work
COPY rust-toolchain.toml /opt/du-t3-template/rust-toolchain.toml
COPY docker/coder/opencode.json /opt/du-t3-template/opencode.json
COPY crates/du-t3-driver/assets/SKILL.md /opt/du-t3-template/.agents/skills/du-t3/SKILL.md
COPY docker/coder/entrypoint.sh /usr/local/bin/du-t3-coder-entrypoint
RUN chmod 0755 /usr/local/bin/du-t3-coder-entrypoint

# Pre-warm Cargo & cargo-du-t3 artifacts for `du-t3 = "0.1.0"` so container
# runs compile offline in ~1s.
RUN mkdir -p /tmp/warm/src \
    && cat > /tmp/warm/Cargo.toml <<'EOF'
[package]
name = "du-t3-warm"
version = "0.1.0"
edition = "2024"

[dependencies]
du-t3 = "0.1.0"
EOF
RUN cat > /tmp/warm/src/lib.rs <<'EOF'
du_t3::setup!();
use du_t3::std::TNat;
du_t3::program! {
    zfn Id<N: TNat::AsTrait>: TNat::AsTrait { N }
}
EOF
RUN cp /opt/du-t3-template/rust-toolchain.toml /tmp/warm/rust-toolchain.toml \
    && cd /tmp/warm \
    && CARGO_TARGET_DIR=/opt/cargo-target-seed cargo check \
    && CARGO_TARGET_DIR=/opt/cargo-target-seed cargo du-t3 check \
    && CARGO_TARGET_DIR=/opt/cargo-target-seed cargo du-t3 list --json >/dev/null \
    && cp /tmp/warm/Cargo.lock /opt/du-t3-template/Cargo.lock \
    && rm -rf /tmp/warm \
    && chmod -R a+rX /opt/du-t3-template /opt/cargo-target-seed \
    && chmod 0777 /work

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/du-t3-coder-entrypoint"]
