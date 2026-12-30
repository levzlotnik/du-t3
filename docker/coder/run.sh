#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat >&2 <<'EOF'
Usage:
  docker/coder/run.sh <crate-dir> [options...] [opencode run flags...] "<prompt>"

Options:
  --port <port|0>         Host loopback port for live browser/TUI peek (default: 4196; 0 = headless)
  --log-dir <dir|none>    Trajectory & log output dir (default: semantics_probes/coder_logs/<crate>-<ts>)
  --workflow <name>       Preset: new_project | new_feature | fill_holes | fix | explore | audit
  --read-only             Mount src/ and tests/ read-only and skip write verification gates
  --ro-tests              Mount tests/ read-only inside the container (kernel-enforced)
  --ro-path <relpath>     Overlay a file or subdir under the crate read-only (repeatable;
                          also auto-loaded from <crate-dir>/.eval-ro if present)
  --no-gates              Skip post-run verification gates (`dtt check`, `cargo test`, `cargo doc`, LoC)
  --host-network          Opt in to `--network=host` (default: bridge + loopback-published peek port)
  --add-host-gateway      Add `--add-host=host.docker.internal:host-gateway` for host-localhost LLMs
  --memory <limit>        Container memory limit (default: 8g)
  --cpus <count>          Container CPU limit (default: 4)
  --pids-limit <count>    Container PIDs limit (default: 512)
  --timeout <secs>        Optional host-side timeout (sends SIGTERM, then SIGKILL after 25s)

Examples:
  docker/coder/run.sh examples/registry \
    --model <provider>/<model> \
    "Add a new aggregate query..."

  # Read-only audit (mounts src/ & tests/ :ro, headless by default):
  docker/coder/run.sh examples/tensor --workflow audit \
    --model <provider>/<model> \
    "Audit unsafe boundaries and DTT invariants"
EOF
}

if [[ $# -lt 2 ]]; then
  usage
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

RAW_CRATE_DIR="$1"
shift

SERVE_PORT="${OPENCODE_SERVE_PORT:-4196}"
PORT_EXPLICIT=0
LOG_DIR="${DU_T3_CODER_LOG_DIR:-}"
WORKFLOW=""
READ_ONLY=0
RO_PATHS=()
RUN_GATES=1
HOST_NETWORK=0
ADD_HOST_GATEWAY=0
MEMORY="${DU_T3_CODER_MEMORY:-8g}"
CPUS="${DU_T3_CODER_CPUS:-4}"
PIDS_LIMIT="${DU_T3_CODER_PIDS_LIMIT:-512}"
TIMEOUT_SECS="${DU_T3_CODER_TIMEOUT:-0}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)
      SERVE_PORT="$2"
      PORT_EXPLICIT=1
      shift 2
      ;;
    --log-dir)
      LOG_DIR="$2"
      shift 2
      ;;
    --workflow)
      WORKFLOW="$2"
      shift 2
      ;;
    --read-only)
      READ_ONLY=1
      RUN_GATES=0
      shift
      ;;
    --ro-tests)
      RO_PATHS+=("tests")
      shift
      ;;
    --ro-path)
      RO_PATHS+=("$2")
      shift 2
      ;;
    --no-gates)
      RUN_GATES=0
      shift
      ;;
    --host-network)
      HOST_NETWORK=1
      shift
      ;;
    --add-host-gateway)
      ADD_HOST_GATEWAY=1
      shift
      ;;
    --memory)
      MEMORY="$2"
      shift 2
      ;;
    --cpus)
      CPUS="$2"
      shift 2
      ;;
    --pids-limit)
      PIDS_LIMIT="$2"
      shift 2
      ;;
    --timeout)
      TIMEOUT_SECS="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      break
      ;;
  esac
done

if [[ $# -eq 0 ]]; then
  echo "[du-t3-coder] ERROR: missing prompt/opencode arguments" >&2
  usage
  exit 2
fi

case "$WORKFLOW" in
  "")
    ;;
  new_project|new_feature|fill_holes|fix)
    ;;
  explore|audit)
    READ_ONLY=1
    RUN_GATES=0
    if [[ "$PORT_EXPLICIT" -eq 0 ]]; then
      SERVE_PORT="0"
    fi
    ;;
  *)
    echo "[du-t3-coder] ERROR: unknown --workflow '${WORKFLOW}'" >&2
    exit 2
    ;;
esac

if [[ ! -d "$RAW_CRATE_DIR" ]]; then
  if [[ "$WORKFLOW" == "new_project" ]]; then
    mkdir -p "$RAW_CRATE_DIR/src"
  else
    echo "[du-t3-coder] ERROR: crate directory does not exist: ${RAW_CRATE_DIR}" >&2
    exit 2
  fi
fi

CRATE_DIR="$(cd "$RAW_CRATE_DIR" && pwd)"

if [[ ! -d "${CRATE_DIR}/src" ]]; then
  if [[ "$WORKFLOW" == "new_project" ]]; then
    mkdir -p "${CRATE_DIR}/src"
  else
    echo "[du-t3-coder] ERROR: missing ${CRATE_DIR}/src" >&2
    exit 2
  fi
fi

# Extract package.name from Cargo.toml (falls back to directory basename for new_project).
CRATE_NAME=""
if [[ -f "${CRATE_DIR}/Cargo.toml" ]]; then
  in_pkg=0
  while IFS= read -r line; do
    trimmed="${line#"${line%%[![:space:]]*}"}"
    if [[ "$trimmed" == "[package]"* ]]; then
      in_pkg=1
      continue
    elif [[ "$trimmed" == "["* ]]; then
      in_pkg=0
      continue
    fi
    if [[ "$in_pkg" -eq 1 && "$trimmed" =~ ^name[[:space:]]*=[[:space:]]*\"([^\"]+)\" ]]; then
      CRATE_NAME="${BASH_REMATCH[1]}"
      break
    fi
  done < "${CRATE_DIR}/Cargo.toml"
elif [[ "$WORKFLOW" == "new_project" ]]; then
  CRATE_NAME="$(basename "$CRATE_DIR")"
else
  echo "[du-t3-coder] ERROR: missing ${CRATE_DIR}/Cargo.toml" >&2
  exit 2
fi

if [[ ! "$CRATE_NAME" =~ ^[A-Za-z0-9_-]+$ ]]; then
  echo "[du-t3-coder] ERROR: invalid or missing package.name in ${CRATE_DIR}/Cargo.toml: '${CRATE_NAME}'" >&2
  exit 2
fi

IMAGE="${DU_T3_CODER_IMAGE:-du-t3-coder}"
PASSWORD="${OPENCODE_PASSWORD:-$(head -c 12 /dev/urandom | base64 | tr '/+' '_-' | tr -d '=')}"

if [[ -z "${LOG_DIR}" ]]; then
  STAMP="$(date -u +%Y%m%d-%H%M%S)"
  LOG_DIR="${REPO_ROOT}/semantics_probes/coder_logs/${CRATE_NAME}-${STAMP}"
fi

MOUNT_OPT=""
if [[ "$READ_ONLY" -eq 1 ]]; then
  MOUNT_OPT=":ro"
fi

DOCKER_ARGS=(
  run --rm -i
  --init
  --cap-drop=ALL
  --security-opt=no-new-privileges
  --memory "${MEMORY}"
  --cpus "${CPUS}"
  --pids-limit "${PIDS_LIMIT}"
  --stop-timeout 20
  --user "$(id -u):$(id -g)"
  -e "DU_T3_CRATE_NAME=${CRATE_NAME}"
  -e "OPENCODE_SERVE_PORT=${SERVE_PORT}"
  -e "OPENCODE_PASSWORD=${PASSWORD}"
  -e "DU_T3_CODER_READ_ONLY=${READ_ONLY}"
  -e "DU_T3_CODER_RUN_GATES=${RUN_GATES}"
  -v "${CRATE_DIR}/src:/work/src${MOUNT_OPT}"
)

if [[ "$HOST_NETWORK" -eq 1 ]]; then
  DOCKER_ARGS+=(--network=host -e "OPENCODE_SERVE_HOST=127.0.0.1")
else
  DOCKER_ARGS+=(-e "OPENCODE_SERVE_HOST=0.0.0.0")
  if [[ "$SERVE_PORT" != "0" ]]; then
    DOCKER_ARGS+=(-p "127.0.0.1:${SERVE_PORT}:${SERVE_PORT}")
  fi
  if [[ "$ADD_HOST_GATEWAY" -eq 1 ]]; then
    DOCKER_ARGS+=(--add-host=host.docker.internal:host-gateway)
  fi
  if [[ -f "${HOME}/.config/opencode/opencode.json" ]] && command -v jq >/dev/null 2>&1; then
    while IFS= read -r host; do
      [[ -z "$host" ]] && continue
      case "$host" in
        localhost|127.*|::1) continue ;;
      esac
      if [[ "$host" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        continue
      fi
      if [[ "$host" != *.* || "$host" == *.lan || "$host" == *.local || "$host" == *.internal || "$host" == *.ts.net ]]; then
        ip=""
        read -r ip _ < <(getent ahostsv4 "$host" 2>/dev/null || true)
        if [[ -n "$ip" && "$ip" != 127.* ]]; then
          DOCKER_ARGS+=(--add-host="${host}:${ip}")
        fi
      fi
    done < <(
      jq -r '
        (.providers // .provider // {}) | to_entries[]?
        | (.value.settings.baseURL // .value.options.baseURL // .value.baseURL // empty)
        | capture("^https?://(?<h>[^/:?#]+)")?
        | .h
      ' "${HOME}/.config/opencode/opencode.json" 2>/dev/null | sort -u
    )
  fi
fi

# Load optional per-crate read-only manifest (.eval-ro), one relative path per line.
if [[ -f "${CRATE_DIR}/.eval-ro" ]]; then
  while IFS= read -r ro_line || [[ -n "$ro_line" ]]; do
    ro_line="${ro_line%%#*}"
    ro_line="${ro_line#"${ro_line%%[![:space:]]*}"}"
    ro_line="${ro_line%"${ro_line##*[![:space:]]}"}"
    ro_line="${ro_line#./}"
    ro_line="${ro_line%/}"
    [[ -z "$ro_line" ]] && continue
    RO_PATHS+=("$ro_line")
  done < "${CRATE_DIR}/.eval-ro"
fi

# Deduplicate and validate RO_PATHS (relative paths without .. traversal).
DEDUP_RO_PATHS=()
TESTS_RO=0
if [[ "$READ_ONLY" -eq 1 ]]; then
  TESTS_RO=1
fi
for ro_p in "${RO_PATHS[@]}"; do
  ro_p="${ro_p#./}"
  ro_p="${ro_p%/}"
  [[ -z "$ro_p" ]] && continue
  if [[ "$ro_p" == /* || "$ro_p" == ".." || "$ro_p" == ../* || "$ro_p" == */.. || "$ro_p" == */../* ]]; then
    echo "[du-t3-coder] ERROR: invalid --ro-path '${ro_p}' (must be a relative path inside the crate)" >&2
    exit 2
  fi
  if [[ "$ro_p" == "tests" ]]; then
    TESTS_RO=1
  fi
  seen=0
  for existing in "${DEDUP_RO_PATHS[@]}"; do
    if [[ "$existing" == "$ro_p" ]]; then
      seen=1
      break
    fi
  done
  if [[ "$seen" -eq 0 ]]; then
    DEDUP_RO_PATHS+=("$ro_p")
  fi
done

if [[ -d "${CRATE_DIR}/tests" ]]; then
  TESTS_MOUNT_OPT="${MOUNT_OPT}"
  if [[ "$TESTS_RO" -eq 1 ]]; then
    TESTS_MOUNT_OPT=":ro"
  fi
  DOCKER_ARGS+=(-v "${CRATE_DIR}/tests:/work/tests${TESTS_MOUNT_OPT}")
fi

if [[ "$READ_ONLY" -eq 0 ]]; then
  for ro_p in "${DEDUP_RO_PATHS[@]}"; do
    [[ "$ro_p" == "tests" || "$ro_p" == "src" || "$ro_p" == "Cargo.toml" ]] && continue
    if [[ -e "${CRATE_DIR}/${ro_p}" ]]; then
      DOCKER_ARGS+=(-v "${CRATE_DIR}/${ro_p}:/work/${ro_p}:ro")
    fi
  done
fi

if [[ "${LOG_DIR}" != "none" ]]; then
  mkdir -p "${LOG_DIR}"
  LOG_DIR="$(cd "${LOG_DIR}" && pwd)"
  IMAGE_ID="$(docker image inspect --format '{{.Id}}' "$IMAGE" 2>/dev/null || true)"
  REPO_HEAD="$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || true)"
  if command -v jq >/dev/null 2>&1; then
    jq -n \
      --arg crate_name "$CRATE_NAME" \
      --arg crate_dir "$CRATE_DIR" \
      --arg image "$IMAGE" \
      --arg image_id "$IMAGE_ID" \
      --arg repo_head "$REPO_HEAD" \
      --arg workflow "$WORKFLOW" \
      --arg read_only "$READ_ONLY" \
      --arg started_utc "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
      --args \
      '{
        crate_name: $crate_name,
        crate_dir: $crate_dir,
        image: $image,
        image_id: (if $image_id == "" then null else $image_id end),
        repo_head: (if $repo_head == "" then null else $repo_head end),
        workflow: (if $workflow == "" then null else $workflow end),
        read_only: ($read_only == "1"),
        started_utc: $started_utc,
        opencode_args: $ARGS.positional
      }' -- "$@" > "${LOG_DIR}/meta.json"
  fi
  DOCKER_ARGS+=(-v "${LOG_DIR}:/logs")
  echo "[du-t3-coder] recording trajectory to ${LOG_DIR}" >&2
fi

if [[ -f "${HOME}/.config/opencode/opencode.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.config/opencode/opencode.json:/host-config/opencode.json:ro")
fi

if [[ -f "${HOME}/.local/share/opencode/auth.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.local/share/opencode/auth.json:/host-config/auth.json:ro")
fi

OPENCODE_RUN_ARGS=("$@")
if [[ -n "$WORKFLOW" ]]; then
  HAS_AGENT_FLAG=0
  for arg in "${OPENCODE_RUN_ARGS[@]}"; do
    if [[ "$arg" == "--agent" || "$arg" == --agent=* ]]; then
      HAS_AGENT_FLAG=1
      break
    fi
  done
  if [[ "$HAS_AGENT_FLAG" -eq 0 ]]; then
    OPENCODE_RUN_ARGS=(--agent "$WORKFLOW" "${OPENCODE_RUN_ARGS[@]}")
  fi
fi

if [[ -n "${DU_T3_CODER_CONTAINER_NAME:-}" ]]; then
  DOCKER_ARGS+=(--name "$DU_T3_CODER_CONTAINER_NAME")
fi

if [[ "$TIMEOUT_SECS" != "0" ]]; then
  timeout -s TERM -k 25s "${TIMEOUT_SECS}" docker "${DOCKER_ARGS[@]}" "$IMAGE" "${OPENCODE_RUN_ARGS[@]}"
  STATUS=$?
  if [[ -n "${DU_T3_CODER_CONTAINER_NAME:-}" ]]; then
    docker rm -f "$DU_T3_CODER_CONTAINER_NAME" >/dev/null 2>&1 || true
  fi
  exit "$STATUS"
else
  exec docker "${DOCKER_ARGS[@]}" "$IMAGE" "${OPENCODE_RUN_ARGS[@]}"
fi
