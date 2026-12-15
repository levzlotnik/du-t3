#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 2 ]]; then
  cat >&2 <<'EOF'
Usage:
  docker/coder/run.sh <crate-dir> [--port <port|0>] [--log-dir <dir|none>] [opencode run flags...] "<prompt>"

Examples:
  docker/coder/run.sh examples/registry \
    --model lan-tiger/deepseek-v4.1-flash-1017-q8-dspark \
    "Rebuild src/ and tests/..."

  # Custom trajectory output directory:
  docker/coder/run.sh semantics_probes/numerics_work \
    --log-dir semantics_probes/coder_logs/my-run \
    --model lan-leopard/qwen4-35b-a3b-fp8 \
    "Refactor numerics..."

  # Headless with no live peek server:
  docker/coder/run.sh examples/registry --port 0 "Check crate..."
EOF
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

CRATE_DIR="$(cd "$1" && pwd)"
shift

SERVE_PORT="${OPENCODE_SERVE_PORT:-4196}"
LOG_DIR="${DU_T3_CODER_LOG_DIR:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)
      SERVE_PORT="$2"
      shift 2
      ;;
    --log-dir)
      LOG_DIR="$2"
      shift 2
      ;;
    *)
      break
      ;;
  esac
done

IMAGE="${DU_T3_CODER_IMAGE:-du-t3-coder}"

CRATE_NAME="$(python3 -c '
import re, sys
text = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"^name\s*=\s*\"([^\"]+)\"", text, re.MULTILINE)
if not m:
    raise SystemExit("could not find package name in " + sys.argv[1])
print(m.group(1))
' "$CRATE_DIR/Cargo.toml")"

if [[ -z "${LOG_DIR}" ]]; then
  STAMP="$(date -u +%Y%m%d-%H%M%S)"
  LOG_DIR="${REPO_ROOT}/semantics_probes/coder_logs/${CRATE_NAME}-${STAMP}"
fi

DOCKER_ARGS=(
  run --rm -i
  --network=host
  --user "$(id -u):$(id -g)"
  -e "DU_T3_CRATE_NAME=${CRATE_NAME}"
  -e "OPENCODE_SERVE_PORT=${SERVE_PORT}"
  -e "OPENCODE_PASSWORD=${OPENCODE_PASSWORD:-du-t3-coder}"
  -v "${CRATE_DIR}/src:/work/src"
)

if [[ -d "${CRATE_DIR}/tests" ]]; then
  DOCKER_ARGS+=(-v "${CRATE_DIR}/tests:/work/tests")
fi

if [[ "${LOG_DIR}" != "none" ]]; then
  mkdir -p "${LOG_DIR}"
  LOG_DIR="$(cd "${LOG_DIR}" && pwd)"
  python3 -c '
import datetime, json, sys
meta = {
    "crate_name": sys.argv[1],
    "crate_dir": sys.argv[2],
    "image": sys.argv[3],
    "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "opencode_args": sys.argv[5:],
}
with open(sys.argv[4], "w", encoding="utf-8") as f:
    json.dump(meta, f, indent=2)
    f.write("\n")
' "${CRATE_NAME}" "${CRATE_DIR}" "${IMAGE}" "${LOG_DIR}/meta.json" "$@"
  DOCKER_ARGS+=(-v "${LOG_DIR}:/logs")
  cat >&2 <<EOF
[du-t3-coder] recording trajectory to ${LOG_DIR}
EOF
fi

if [[ -f "${HOME}/.config/opencode/opencode.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.config/opencode/opencode.json:/host-config/opencode.json:ro")
fi

if [[ -f "${HOME}/.local/share/opencode/auth.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.local/share/opencode/auth.json:/host-config/auth.json:ro")
fi

exec docker "${DOCKER_ARGS[@]}" "$IMAGE" "$@"
