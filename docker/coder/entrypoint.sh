#!/usr/bin/env bash
set -euo pipefail

export HOME="/tmp/coder-home"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CACHE_HOME="$HOME/.cache"
export XDG_STATE_HOME="$HOME/.local/state"
export CARGO_HOME="/tmp/cargo-home"
export CARGO_TARGET_DIR="/tmp/cargo-target"

mkdir -p \
  "$XDG_CONFIG_HOME/opencode" \
  "$XDG_DATA_HOME/opencode" \
  "$XDG_CACHE_HOME" \
  "$XDG_STATE_HOME" \
  /work/.agents/skills/du-t3 \
  /work/.opencode/agents

if [[ -f /host-config/opencode.json ]]; then
  cp /host-config/opencode.json "$XDG_CONFIG_HOME/opencode/opencode.json"
fi
if [[ -f /host-config/auth.json ]]; then
  cp /host-config/auth.json "$XDG_DATA_HOME/opencode/auth.json"
  chmod 0600 "$XDG_DATA_HOME/opencode/auth.json"
fi

CRATE_NAME="${DU_T3_CRATE_NAME:-du-t3-sandbox}"
if [[ ! "$CRATE_NAME" =~ ^[A-Za-z0-9_-]+$ ]]; then
  echo "[du-t3-coder] invalid crate name: ${CRATE_NAME}" >&2
  exit 2
fi

CARGO_TEMPLATE="$(< /opt/du-t3-template/Cargo.toml.template)"
printf '%s\n' "${CARGO_TEMPLATE/__CRATE_NAME__/$CRATE_NAME}" > /work/Cargo.toml

cp /opt/du-t3-template/rust-toolchain.toml /work/rust-toolchain.toml
cp /opt/du-t3-template/opencode.json /work/opencode.json
cp /opt/du-t3-template/.opencode/agents/*.md /work/.opencode/agents/
cp /opt/du-t3-template/.agents/skills/du-t3/SKILL.md /work/.agents/skills/du-t3/SKILL.md
cp /opt/du-t3-template/Cargo.lock /work/Cargo.lock

if [[ ! -d "$CARGO_HOME" ]]; then
  cp -a /opt/cargo-home-seed "$CARGO_HOME"
fi
if [[ ! -d "$CARGO_TARGET_DIR" ]]; then
  cp -a /opt/cargo-target-seed "$CARGO_TARGET_DIR"
fi

# Snapshot mounted source trees before the agent runs so we can emit a diff.
mkdir -p /tmp/work-before
if [[ -d /work/src ]]; then
  cp -a /work/src /tmp/work-before/src
fi
if [[ -d /work/tests ]]; then
  cp -a /work/tests /tmp/work-before/tests
fi

cd /work

PORT="${OPENCODE_SERVE_PORT:-4196}"
SERVE_HOST="${OPENCODE_SERVE_HOST:-0.0.0.0}"
READ_ONLY="${DU_T3_CODER_READ_ONLY:-0}"
RUN_GATES="${DU_T3_CODER_RUN_GATES:-1}"
if [[ "$READ_ONLY" == "1" ]]; then
  RUN_GATES="0"
fi

SERVE_PID=""
RUN_PID=""
CLEANED_UP=0
AGENT_EXIT=0
GATES_EXIT="skipped"
TRAJECTORIES_EXPORTED=0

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
  sessions_json="$(timeout 8s opencode session list "${mode_args[@]}" --format json 2>/dev/null || true)"
  if [[ -n "$sessions_json" ]]; then
    local sids=""
    sids="$(printf '%s' "$sessions_json" | jq -r '(if type == "object" then (.sessions // []) else . end)[]? | .id? // empty' 2>/dev/null || true)"
    while IFS= read -r sid; do
      [[ -z "$sid" ]] && continue
      local safe_sid="${sid//[^A-Za-z0-9_.-]/_}"
      if timeout 8s opencode session export "${mode_args[@]}" "$sid" > "/logs/session-${safe_sid}.json" 2>/dev/null; then
        TRAJECTORIES_EXPORTED=$((TRAJECTORIES_EXPORTED + 1))
      else
        rm -f "/logs/session-${safe_sid}.json"
      fi
    done <<< "$sids"
  fi

  if [[ "$TRAJECTORIES_EXPORTED" -eq 0 ]]; then
    echo "[du-t3-coder] WARNING: exported 0 OpenCode session trajectories (opencode.db still copied if present)" >&2
  fi
}

write_changes_diff() {
  if [[ ! -d /logs ]]; then
    return
  fi
  local diff_out="/logs/changes.diff"
  : > "$diff_out"
  if [[ -d /tmp/work-before/src && -d /work/src ]]; then
    diff -ruN /tmp/work-before/src /work/src >> "$diff_out" || true
  fi
  if [[ -d /tmp/work-before/tests && -d /work/tests ]]; then
    diff -ruN /tmp/work-before/tests /work/tests >> "$diff_out" || true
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
  jq -n \
    --arg finished_utc "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    --argjson agent_exit "$AGENT_EXIT" \
    --arg gates_exit "$GATES_EXIT" \
    --argjson trajectories "$TRAJECTORIES_EXPORTED" \
    --arg read_only "$READ_ONLY" \
    '{
      finished_utc: $finished_utc,
      agent_exit_code: $agent_exit,
      gates_ok: (if $gates_exit == "skipped" then null else ($gates_exit == "0") end),
      trajectories_exported: $trajectories,
      read_only: ($read_only == "1")
    }' > /logs/summary.json 2>/dev/null || true
}

run_verification_gates() {
  if [[ "$RUN_GATES" != "1" ]]; then
    return 0
  fi

  local dtt_ok="false"
  local dtt_code=1
  local dtt_json=""
  set +e
  dtt_json="$(cargo du-t3 check --json 2>/tmp/gate-dtt.err)"
  dtt_code=$?
  set -e
  if [[ "$dtt_code" -eq 0 ]] && printf '%s' "$dtt_json" | jq -e '.ok == true' >/dev/null 2>&1; then
    dtt_ok="true"
  fi

  local test_ok="false"
  local test_code=1
  set +e
  cargo test >/tmp/gate-test.out 2>&1
  test_code=$?
  set -e
  if [[ "$test_code" -eq 0 ]]; then
    test_ok="true"
  fi

  local doc_ok="false"
  local doc_code=1
  set +e
  RUSTDOCFLAGS="-D warnings" cargo doc --no-deps >/tmp/gate-doc.out 2>&1
  doc_code=$?
  set -e
  if [[ "$doc_code" -eq 0 ]]; then
    doc_ok="true"
  fi

  local loc_ok="true"
  local max_loc=0
  local oversized_json="[]"
  while IFS= read -r -d '' rs_file; do
    local lines
    lines="$(wc -l < "$rs_file")"
    if (( lines > max_loc )); then
      max_loc=$lines
    fi
    if (( lines >= 1000 )); then
      loc_ok="false"
      oversized_json="$(jq -c --arg f "$rs_file" --argjson l "$lines" '. + [{file: $f, lines: $l}]' <<< "$oversized_json")"
    fi
  done < <(find /work/src /work/tests -type f -name '*.rs' -print0 2>/dev/null)

  local all_ok="false"
  if [[ "$dtt_ok" == "true" && "$test_ok" == "true" && "$doc_ok" == "true" && "$loc_ok" == "true" ]]; then
    all_ok="true"
    GATES_EXIT="0"
  else
    GATES_EXIT="1"
  fi

  if [[ -d /logs ]]; then
    jq -n \
      --argjson ok "$all_ok" \
      --argjson dtt_ok "$dtt_ok" \
      --argjson dtt_code "$dtt_code" \
      --argjson test_ok "$test_ok" \
      --argjson test_code "$test_code" \
      --arg test_tail "$(tail -n 60 /tmp/gate-test.out 2>/dev/null || true)" \
      --argjson doc_ok "$doc_ok" \
      --argjson doc_code "$doc_code" \
      --arg doc_tail "$(tail -n 60 /tmp/gate-doc.out 2>/dev/null || true)" \
      --argjson loc_ok "$loc_ok" \
      --argjson max_loc "$max_loc" \
      --argjson oversized "$oversized_json" \
      '{
        ok: $ok,
        dtt_check: { ok: $dtt_ok, exit_code: $dtt_code },
        cargo_test: { ok: $test_ok, exit_code: $test_code, tail: $test_tail },
        cargo_doc: { ok: $doc_ok, exit_code: $doc_code, tail: $doc_tail },
        loc_hygiene: { ok: $loc_ok, max_loc: $max_loc, oversized: $oversized }
      }' > /logs/gates.json
  fi

  if [[ "$all_ok" == "true" ]]; then
    echo "[du-t3-coder] gates PASSED (dtt_check=true cargo_test=true cargo_doc=true max_loc=${max_loc})" >&2
    return 0
  else
    echo "[du-t3-coder] gates FAILED (dtt_check=${dtt_ok} cargo_test=${test_ok} cargo_doc=${doc_ok} loc_ok=${loc_ok}; see /logs/gates.json)" >&2
    return 1
  fi
}

cleanup() {
  if [[ "$CLEANED_UP" -eq 1 ]]; then
    return
  fi
  CLEANED_UP=1
  write_changes_diff || true
  persist_db_and_logs || true
  if [[ -n "$SERVE_PID" ]]; then
    kill "$SERVE_PID" >/dev/null 2>&1 || true
    wait "$SERVE_PID" >/dev/null 2>&1 || true
    SERVE_PID=""
  fi
  export_trajectories || true
  persist_db_and_logs || true
}

on_signal() {
  AGENT_EXIT="$1"
  if [[ -n "$RUN_PID" ]]; then
    kill -TERM "$RUN_PID" >/dev/null 2>&1 || true
    for _ in $(seq 1 20); do
      if ! kill -0 "$RUN_PID" >/dev/null 2>&1; then
        break
      fi
      sleep 0.1
    done
    if kill -0 "$RUN_PID" >/dev/null 2>&1; then
      kill -KILL "$RUN_PID" >/dev/null 2>&1 || true
    fi
    wait "$RUN_PID" >/dev/null 2>&1 || true
    RUN_PID=""
  fi
  cleanup
  exit "$1"
}

trap cleanup EXIT
trap 'on_signal 143' TERM
trap 'on_signal 130' INT

run_opencode() {
  local status=0
  set +e
  if [[ -d /logs ]]; then
    opencode "$@" > >(tee /logs/transcript.txt) 2>&1 &
    RUN_PID=$!
    wait "$RUN_PID"
    status=$?
  else
    opencode "$@" &
    RUN_PID=$!
    wait "$RUN_PID"
    status=$?
  fi
  RUN_PID=""
  return "$status"
}

if [[ "$PORT" == "0" ]]; then
  set +e
  run_opencode run --standalone --auto "$@"
  AGENT_EXIT=$?
  set -e
else
  if [[ -z "${OPENCODE_PASSWORD:-}" ]]; then
    OPENCODE_PASSWORD="$(head -c 12 /dev/urandom | base64 | tr '/+' '_-' | tr -d '=')"
  fi
  export OPENCODE_PASSWORD

  opencode serve --hostname "$SERVE_HOST" --port "$PORT" >/tmp/opencode-serve.log 2>&1 &
  SERVE_PID=$!

  READY=0
  for _ in $(seq 1 50); do
    if ! kill -0 "$SERVE_PID" >/dev/null 2>&1; then
      echo "[du-t3-coder] ERROR: opencode serve exited prematurely on ${SERVE_HOST}:${PORT}:" >&2
      cat /tmp/opencode-serve.log >&2 || true
      AGENT_EXIT=1
      exit 1
    fi
    if curl -sS "http://127.0.0.1:${PORT}/" >/dev/null 2>&1; then
      READY=1
      break
    fi
    sleep 0.2
  done

  if [[ "$READY" -ne 1 ]]; then
    echo "[du-t3-coder] ERROR: opencode serve did not become ready on ${SERVE_HOST}:${PORT} within 10s:" >&2
    cat /tmp/opencode-serve.log >&2 || true
    AGENT_EXIT=1
    exit 1
  fi

  cat >&2 <<EOF
[du-t3-coder] live server ready on http://127.0.0.1:${PORT} (bound ${SERVE_HOST}:${PORT} inside container)
[du-t3-coder] browser UI: http://127.0.0.1:${PORT} (user: opencode, pass: ${OPENCODE_PASSWORD})
[du-t3-coder] peek via TUI: OPENCODE_PASSWORD=${OPENCODE_PASSWORD} opencode --server http://127.0.0.1:${PORT}
EOF

  set +e
  run_opencode run --server "http://127.0.0.1:${PORT}" --auto "$@"
  AGENT_EXIT=$?
  set -e
fi

if [[ -d /logs ]]; then
  jq -n \
    --arg run_gates "$RUN_GATES" \
    --arg agent_exit "$AGENT_EXIT" \
    --arg env_gates "${DU_T3_CODER_RUN_GATES:-}" \
    --arg read_only "$READ_ONLY" \
    '{
      run_gates: $run_gates,
      agent_exit: $agent_exit,
      env_gates: $env_gates,
      read_only: $read_only
    }' > /logs/entrypoint-debug.json 2>/dev/null || true
fi

if [[ "$RUN_GATES" == "1" ]]; then
  if ! run_verification_gates; then
    exit 1
  fi
fi

exit "$AGENT_EXIT"
