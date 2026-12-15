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
SERVE_PID=""

export_trajectories() {
  if [[ ! -d /logs ]]; then
    return
  fi

  local mode_args=()
  if [[ -n "$SERVE_PID" ]] && kill -0 "$SERVE_PID" >/dev/null 2>&1; then
    mode_args=(--server "http://127.0.0.1:${PORT}")
  else
    mode_args=(--standalone)
  fi

  local sessions_json=""
  sessions_json="$(opencode session list "${mode_args[@]}" --format json 2>/dev/null || true)"
  if [[ -n "$sessions_json" ]]; then
    python3 -c '
import json, sys
try:
    data = json.loads(sys.argv[1])
except Exception:
    sys.exit(0)
if isinstance(data, dict):
    data = data.get("sessions", [])
for item in data:
    sid = item.get("id") if isinstance(item, dict) else None
    if sid:
        print(sid)
' "$sessions_json" | while IFS= read -r sid; do
      [[ -z "$sid" ]] && continue
      opencode session export "${mode_args[@]}" "$sid" > "/logs/session-${sid}.json" 2>/dev/null || true
    done
  fi
}

persist_db_and_logs() {
  if [[ ! -d /logs ]]; then
    return
  fi
  if [[ -f /tmp/opencode-serve.log ]]; then
    cp /tmp/opencode-serve.log /logs/opencode-serve.log 2>/dev/null || true
  fi
  for f in "$XDG_DATA_HOME/opencode"/opencode.db*; do
    if [[ -f "$f" ]]; then
      cp "$f" "/logs/$(basename "$f")" 2>/dev/null || true
    fi
  done
}

cleanup() {
  export_trajectories || true
  if [[ -n "$SERVE_PID" ]]; then
    kill "$SERVE_PID" >/dev/null 2>&1 || true
    wait "$SERVE_PID" >/dev/null 2>&1 || true
    SERVE_PID=""
  fi
  persist_db_and_logs || true
}
trap cleanup EXIT

run_opencode() {
  if [[ -d /logs ]]; then
    opencode "$@" 2>&1 | tee /logs/transcript.txt
  else
    opencode "$@"
  fi
}

if [[ "$PORT" == "0" ]]; then
  run_opencode run --standalone --auto "$@"
  exit $?
fi

export OPENCODE_PASSWORD="${OPENCODE_PASSWORD:-du-t3-coder}"

opencode serve --hostname 127.0.0.1 --port "$PORT" >/tmp/opencode-serve.log 2>&1 &
SERVE_PID=$!

for _ in $(seq 1 50); do
  if curl -sS "http://127.0.0.1:${PORT}/" >/dev/null 2>&1; then
    break
  fi
  sleep 0.2
done

cat >&2 <<EOF
[du-t3-coder] live server ready on http://127.0.0.1:${PORT}
[du-t3-coder] browser UI: http://127.0.0.1:${PORT} (user: opencode, pass: ${OPENCODE_PASSWORD})
[du-t3-coder] peek via TUI: OPENCODE_PASSWORD=${OPENCODE_PASSWORD} opencode --server http://127.0.0.1:${PORT}
EOF

run_opencode run --server "http://127.0.0.1:${PORT}" --auto "$@"
