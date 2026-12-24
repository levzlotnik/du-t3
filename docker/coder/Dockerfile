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
      diffutils \
      jq \
    && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y \
      --profile minimal \
      --default-toolchain 1.99.1 \
      --component rustc-dev \
      --component rust-src \
      --component rust-analyzer \
      --component clippy \
      --component rustfmt \
    && chmod -R a+rX "$RUSTUP_HOME" "$CARGO_HOME"

# ---------------------------------------------------------------------------
# Stage 2: Build cargo-du-t3
# ---------------------------------------------------------------------------
FROM base AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY examples ./examples

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    mkdir -p /out \
    && RUSTC_BOOTSTRAP=1 cargo build --release \
         -p cargo-du-t3 --features driver --bin cargo-du-t3 \
    && cp target/release/cargo-du-t3 /out/cargo-du-t3 \
    && cargo install rust-analyzer-mcp --version 0.4.0 --locked --root /out-ra \
    && cp /out-ra/bin/rust-analyzer-mcp /out/rust-analyzer-mcp \
    && rm -rf /out-ra

# ---------------------------------------------------------------------------
# Stage 3: Minimal isolated userspace runtime (4 public du-t3 crates only)
# ---------------------------------------------------------------------------
FROM base AS runtime

RUN curl -fsSL https://opencode.ai/v2/install | bash \
    && cp /root/.opencode/bin/opencode /usr/local/bin/opencode \
    && chmod 0755 /usr/local/bin/opencode \
    && rm -rf /root/.opencode \
    && opencode --version

COPY --from=builder /out/cargo-du-t3 /usr/local/bin/cargo-du-t3
COPY --from=builder /out/rust-analyzer-mcp /usr/local/bin/rust-analyzer-mcp
RUN chmod 0755 /usr/local/bin/cargo-du-t3 /usr/local/bin/rust-analyzer-mcp

# Copy only the 4 public userspace `du-t3` crates (no driver, lsp, mcp, or corpus).
COPY docker/coder/assets/du-t3-workspace.toml /opt/du-t3/Cargo.toml
COPY crates/du-t3-core /opt/du-t3/crates/du-t3-core
COPY crates/du-t3-builtins /opt/du-t3/crates/du-t3-builtins
COPY crates/du-t3-macros /opt/du-t3/crates/du-t3-macros
COPY crates/du-t3 /opt/du-t3/crates/du-t3
RUN chmod -R a+rX /opt/du-t3

# Copy full public userspace documentation book (read-only).
COPY README.md /opt/du-t3-docs/README.md
COPY docs/README.md /opt/du-t3-docs/docs-README.md
COPY docs/SUMMARY.md /opt/du-t3-docs/SUMMARY.md
COPY docs/01-getting-started /opt/du-t3-docs/01-getting-started
COPY docs/02-language /opt/du-t3-docs/02-language
COPY docs/03-patterns-and-examples /opt/du-t3-docs/03-patterns-and-examples
COPY docs/04-tooling /opt/du-t3-docs/04-tooling
RUN chmod -R a+rX /opt/du-t3-docs

# Copy static workspace templates, OpenCode agent definition, skill, and entrypoint.
COPY rust-toolchain.toml /opt/du-t3-template/rust-toolchain.toml
COPY docker/coder/opencode.json /opt/du-t3-template/opencode.json
COPY docker/coder/assets/Cargo.toml.template /opt/du-t3-template/Cargo.toml.template
COPY docker/coder/assets/agents /opt/du-t3-template/.opencode/agents
COPY crates/cargo-du-t3/assets/SKILL.md /opt/du-t3-template/.agents/skills/du-t3/SKILL.md
COPY docker/coder/assets/mcp-init.json /tmp/mcp-init.json
COPY docker/coder/assets/warm /tmp/warm
COPY docker/coder/entrypoint.sh /usr/local/bin/du-t3-coder-entrypoint
RUN chmod 0755 /usr/local/bin/du-t3-coder-entrypoint

# Pre-warm Cargo registry cache + target artifacts, and smoke-test CLI + MCP stdio.
RUN mkdir -p /opt/cargo-home-seed /opt/cargo-target-seed /work \
    && cp /opt/du-t3-template/rust-toolchain.toml /tmp/warm/rust-toolchain.toml \
    && cd /tmp/warm \
    && CARGO_HOME=/opt/cargo-home-seed CARGO_TARGET_DIR=/opt/cargo-target-seed cargo check \
    && CARGO_HOME=/opt/cargo-home-seed CARGO_TARGET_DIR=/opt/cargo-target-seed cargo du-t3 check \
    && CARGO_HOME=/opt/cargo-home-seed CARGO_TARGET_DIR=/opt/cargo-target-seed cargo du-t3 list-program --json >/dev/null \
    && CARGO_HOME=/opt/cargo-home-seed CARGO_TARGET_DIR=/opt/cargo-target-seed \
         timeout 15 cargo-du-t3 mcp --project-dir /tmp/warm < /tmp/mcp-init.json \
         | head -n 1 \
         | jq -e '.id == 1 and has("result")' >/dev/null \
    && CARGO_HOME=/opt/cargo-home-seed CARGO_TARGET_DIR=/opt/cargo-target-seed \
         timeout 15 rust-analyzer-mcp < /tmp/mcp-init.json \
         | head -n 1 \
         | jq -e '.id == 1 and has("result")' >/dev/null \
    && cp /tmp/warm/Cargo.lock /opt/du-t3-template/Cargo.lock \
    && rm -rf /tmp/warm /tmp/mcp-init.json \
    && chmod -R a+rX /opt/du-t3-template /opt/cargo-home-seed /opt/cargo-target-seed \
    && chmod 0777 /work

WORKDIR /work
ENTRYPOINT ["/usr/local/bin/du-t3-coder-entrypoint"]
