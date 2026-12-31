#!/usr/bin/env bash
set -euo pipefail

# Builds the compact Cloudflare Durable Object WASM Official Host kernel and bundles
# the text-only official database (.toml) into server/relay/src/assets/ before `wrangler deploy`.

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELAY="$ROOT/server/relay"
DB_DIR="${NEOFOOT_DATABASE_DIR:-$ROOT/../database}"

mkdir -p "$RELAY/src/assets"

echo "[1/3] Building neofoot-server-wasm (profile wasm-server)..."
(cd "$ROOT" && cargo build -p neofoot-server-wasm --target wasm32-unknown-unknown --profile wasm-server)

echo "[2/3] Generating wasm-bindgen JS bindings..."
wasm-bindgen --target web --no-typescript \
  --out-dir "$RELAY/src/assets" \
  "$ROOT/target/wasm32-unknown-unknown/wasm-server/neofoot_server_wasm.wasm"

if [ -d "$DB_DIR/clubs" ]; then
  echo "[3/3] Packing text-only official database from $DB_DIR..."
  python3 - "$DB_DIR" "$RELAY/src/assets/official-db.zip" <<'PY'
import pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for p in sorted(root.rglob("*")):
        if p.is_file() and p.suffix in (".toml", ".txt") and ".git" not in p.parts:
            zf.write(p, p.relative_to(root))
print(f"Packed {out} ({out.stat().st_size // 1024} KB)")
PY
else
  echo "[3/3] Skipping official-db.zip (set NEOFOOT_DATABASE_DIR to pack fresh database)"
fi
