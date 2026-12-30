#!/usr/bin/env bash
# Import a generated file through the running compose app, and print the time and the worker's peak memory.
# Usage: scripts/measure-import.sh [rows] [supplier]   (a new supplier inserts products, a repeated one updates them)
set -euo pipefail
cd "$(dirname "$0")/.."
export MSYS_NO_PATHCONV=1

rows="${1:-1000000}"
supplier="${2:-measure}"
api=http://localhost:18573/api/imports
file=/app/storage/app/measure.csv

# A fresh worker, so its peak memory belongs to this import alone.
docker compose up -d --force-recreate --no-deps worker >/dev/null 2>&1
docker compose exec -T web csv-importer sample:generate "$file" --rows="$rows" 2>/dev/null
local_file="$(mktemp ./measure.XXXXXX)"
trap 'rm -f "$local_file"' EXIT
docker compose exec -T web cat "$file" > "$local_file"
docker compose exec -T web rm "$file"
echo "file: $(wc -c < "$local_file") bytes, $rows rows"

id="$(curl -fsS -F "supplier=$supplier" -F "file=@$local_file;filename=measure.csv" "$api" | grep -oE '"id":[0-9]+' | cut -d: -f2)"
until curl -fsS "$api/$id" | grep -qE '"status":"(completed|failed)"'; do sleep 1; done
curl -fsS "$api/$id"; echo

docker compose exec -T db psql -U postgres -d importer -Atc \
    "select 'seconds: ' || round(extract(epoch from finished_at - started_at), 1) from imports where id = $id"
docker compose exec -T worker sh -c 'echo "worker peak memory (cgroup, includes file cache): $(($(cat /sys/fs/cgroup/memory.peak) / 1048576)) MiB"; grep VmHWM /proc/1/status'
