#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

MODE="dual-gpu"      # dual-gpu | webgpu | webgl
PROFILE="wasm-release"
OUT_DIR="dist"
SERVE=0
PORT="8080"

usage() {
    cat <<'EOF'
Usage: scripts/build-web.sh [options]

Builds the WebAssembly (WASM) version of Halta GUI into a static directory.

Options:
  --dual-gpu       Build both WebGPU (primary) and WebGL2 (fallback) bundles (default)
  --webgpu         Build only the WebGPU bundle (smallest, modern browsers)
  --webgl          Build only the WebGL2-capable bundle (single universal bundle)
  --dev            Use Cargo dev profile for fast local iteration (larger .wasm)
  --out <dir>      Output directory (default: dist)
  --serve [port]   Start a local HTTP server after building (default port: 8080)
  -h, --help       Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dual-gpu) MODE="dual-gpu"; shift ;;
        --webgpu) MODE="webgpu"; shift ;;
        --webgl) MODE="webgl"; shift ;;
        --dev) PROFILE="dev"; shift ;;
        --out)
            OUT_DIR="${2:?missing value for --out}"
            shift 2
            ;;
        --serve)
            SERVE=1
            if [[ $# -gt 1 && "$2" =~ ^[0-9]+$ ]]; then
                PORT="$2"
                shift 2
            else
                shift
            fi
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument '$1'" >&2
            usage >&2
            exit 1
            ;;
    esac
done

# Verify toolchain prerequisites.
if ! rustup target list --installed | grep -qx "wasm32-unknown-unknown"; then
    echo "error: Rust target 'wasm32-unknown-unknown' is not installed." >&2
    echo "       Run: rustup target add wasm32-unknown-unknown" >&2
    exit 1
fi

if ! command -v wasm-bindgen >/dev/null 2>&1; then
    LOCK_VER="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/"/, "", $3); print $3; exit}' Cargo.lock || true)"
    echo "error: 'wasm-bindgen' CLI not found in PATH." >&2
    if [[ -n "$LOCK_VER" ]]; then
        echo "       Run: cargo install wasm-bindgen-cli --version ${LOCK_VER} --locked" >&2
    else
        echo "       Run: cargo install wasm-bindgen-cli --locked" >&2
    fi
    exit 1
fi

LOCK_VER="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/"/, "", $3); print $3; exit}' Cargo.lock || true)"
CLI_VER="$(wasm-bindgen --version | awk '{print $2}')"
if [[ -n "$LOCK_VER" && "$CLI_VER" != "$LOCK_VER" ]]; then
    echo "warning: wasm-bindgen CLI ($CLI_VER) differs from Cargo.lock ($LOCK_VER)." >&2
    echo "         If binding fails, run: cargo install wasm-bindgen-cli --version ${LOCK_VER} --locked" >&2
fi

if [[ "$PROFILE" == "dev" ]]; then
    TARGET_SUBDIR="debug"
    CARGO_PROFILE_ARGS=()
else
    TARGET_SUBDIR="$PROFILE"
    CARGO_PROFILE_ARGS=(--profile "$PROFILE")
fi

WASM_INPUT="target/wasm32-unknown-unknown/${TARGET_SUBDIR}/halta_gui.wasm"

mkdir -p "$OUT_DIR"
rm -rf "$OUT_DIR/snippets"
rm -f \
    "$OUT_DIR"/halta_gui.js \
    "$OUT_DIR"/halta_gui_bg.wasm \
    "$OUT_DIR"/halta_gui_webgl.js \
    "$OUT_DIR"/halta_gui_webgl_bg.wasm \
    "$OUT_DIR"/halta-config.js

build_variant() {
    local out_name="$1"
    shift
    local extra_args=("$@")

    echo "==> Building halta-gui (${out_name}, profile=${PROFILE})..."
    cargo build -p halta-gui --lib --target wasm32-unknown-unknown \
        "${CARGO_PROFILE_ARGS[@]}" "${extra_args[@]}"

    echo "==> Running wasm-bindgen (${out_name})..."
    local bindgen_args=(
        --target web
        --no-typescript
        --out-dir "$OUT_DIR"
        --out-name "$out_name"
    )
    if [[ "$PROFILE" != "dev" ]]; then
        bindgen_args+=(--remove-name-section)
    fi
    wasm-bindgen "${bindgen_args[@]}" "$WASM_INPUT"

    local wasm_out="${OUT_DIR}/${out_name}_bg.wasm"
    if [[ "$PROFILE" != "dev" ]] && command -v wasm-opt >/dev/null 2>&1; then
        echo "==> Optimizing ${wasm_out} with wasm-opt -Oz..."
        wasm-opt -Oz \
            --enable-bulk-memory \
            --enable-nontrapping-float-to-int \
            --enable-reference-types \
            --enable-sign-ext \
            --enable-mutable-globals \
            --enable-multivalue \
            "$wasm_out" -o "${wasm_out}.opt"
        mv "${wasm_out}.opt" "$wasm_out"
    fi
}

HAS_WEBGPU="false"
HAS_WEBGL="false"

case "$MODE" in
    dual-gpu)
        build_variant "halta_gui"
        build_variant "halta_gui_webgl" --features webgl
        HAS_WEBGPU="true"
        HAS_WEBGL="true"
        ;;
    webgpu)
        build_variant "halta_gui"
        HAS_WEBGPU="true"
        ;;
    webgl)
        build_variant "halta_gui_webgl" --features webgl
        HAS_WEBGL="true"
        ;;
esac

cp web/index.html "$OUT_DIR/index.html"
cp assets/logo.svg "$OUT_DIR/logo.svg"
cp assets/logo-64.png "$OUT_DIR/logo-64.png"
cp assets/logo-256.png "$OUT_DIR/logo-256.png"

cat > "$OUT_DIR/halta-config.js" <<EOF
// Auto-generated by scripts/build-web.sh
export const HAS_WEBGPU = ${HAS_WEBGPU};
export const HAS_WEBGL = ${HAS_WEBGL};
EOF

echo ""
echo "==> Web bundle ready in '${OUT_DIR}/':"
for f in "$OUT_DIR"/*.wasm "$OUT_DIR"/*.js; do
    [[ -e "$f" ]] || continue
    raw_bytes="$(wc -c < "$f")"
    raw_kb=$(( (raw_bytes + 512) / 1024 ))
    if command -v gzip >/dev/null 2>&1; then
        gz_bytes="$(gzip -c "$f" | wc -c)"
        gz_kb=$(( (gz_bytes + 512) / 1024 ))
        printf "  %-34s %6d KiB  (gzip: %5d KiB)\n" "$(basename "$f")" "$raw_kb" "$gz_kb"
    else
        printf "  %-34s %6d KiB\n" "$(basename "$f")" "$raw_kb"
    fi
done

if [[ "$SERVE" -eq 1 ]]; then
    echo ""
    echo "==> Serving '${OUT_DIR}/' at http://127.0.0.1:${PORT}/ (Ctrl+C to stop)"
    python3 -c '
import functools, http.server, sys
port, directory = int(sys.argv[1]), sys.argv[2]
class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm", ".js": "text/javascript; charset=utf-8", ".svg": "image/svg+xml"}
http.server.ThreadingHTTPServer(("127.0.0.1", port), functools.partial(Handler, directory=directory)).serve_forever()
' "$PORT" "$OUT_DIR"
fi
