#!/bin/sh
# Local preview for the native (Docker-target) panel.
# Creates a scratch database, seeds nothing, and serves the API.
set -e

cd "$(dirname "$0")"
DB="${XUI_DATABASE_URL:-sqlite://$PWD/.dev/xui-cloud.db?mode=rwc}"
mkdir -p .dev

if [ -z "${SESSION_SECRET:-}" ]; then
  SESSION_SECRET="dev-only-session-secret-please-rotate"
  export SESSION_SECRET
fi

export XUI_DATABASE_URL="$DB"
export XUI_MIGRATIONS_DIR="$PWD/crates/server/migrations"
export XUI_BIND="${XUI_BIND:-127.0.0.1:2053}"

echo "building xui-server..."
cargo build -q -p xui-server

echo "panel API: http://${XUI_BIND}/panel/api/"
exec ./target/debug/xui-server
