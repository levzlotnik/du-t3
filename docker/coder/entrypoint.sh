#!/usr/bin/env bash
set -euo pipefail

export HOME="/tmp/coder-home"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CACHE_HOME="$HOME/.cache"
export XDG_STATE_HOME="$HOME/.local/state"
export CARGO_TARGET_DIR="/tmp/cargo-target"

mkdir -p \
  "$XDG_CONFIG_HOME/opencode" \
  "$XDG_DATA_HOME/opencode" \
  "$XDG_CACHE_HOME" \
  "$XDG_STATE_HOME" \
  /work/.agents/skills/du-t3

if [[ -f /host-config/opencode.json ]]; then
  cp /host-config/opencode.json "$XDG_CONFIG_HOME/opencode/opencode.json"
fi
if [[ -f /host-config/auth.json ]]; then
  cp /host-config/auth.json "$XDG_DATA_HOME/opencode/auth.json"
fi

CRATE_NAME="${DU_T3_CRATE_NAME:-du-t3-sandbox}"

cat > /work/Cargo.toml <<EOF
[package]
name = "${CRATE_NAME}"
version = "0.1.0"
edition = "2024"

[dependencies]
du-t3 = "0.1.0"
EOF

cp /opt/du-t3-template/rust-toolchain.toml /work/rust-toolchain.toml
cp /opt/du-t3-template/opencode.json /work/opencode.json
cp /opt/du-t3-template/.agents/skills/du-t3/SKILL.md /work/.agents/skills/du-t3/SKILL.md
cp /opt/du-t3-template/Cargo.lock /work/Cargo.lock

if [[ ! -d "$CARGO_TARGET_DIR" ]]; then
  cp -a /opt/cargo-target-seed "$CARGO_TARGET_DIR"
fi

cd /work

PORT="${OPENCODE_SERVE_PORT:-4196}"

if [[ "$PORT" == "0" ]]; then
  exec opencode run --standalone --auto "$@"
fi

export OPENCODE_PASSWORD="${OPENCODE_PASSWORD:-du-t3-coder}"

opencode serve --hostname 127.0.0.1 --port "$PORT" >/tmp/opencode-serve.log 2>&1 &
SERVE_PID=$!
cleanup() {
  kill "$SERVE_PID" >/dev/null 2>&1 || true
  wait "$SERVE_PID" >/dev/null 2>&1 || true
}
trap cleanup EXIT

for _ in $(seq 1 50); do
  if curl -sS "http://127.0.0.1:${PORT}/" >/dev/null 2>&1; then
    break
  fi
  sleep 0.2
done

cat >&2 <<EOF
[du-t3-coder] live server ready on http://127.0.0.1:${PORT}
[du-t3-coder] peek via TUI: OPENCODE_PASSWORD=${OPENCODE_PASSWORD} opencode --server http://127.0.0.1:${PORT}
EOF

opencode run --server "http://127.0.0.1:${PORT}" --auto "$@"
