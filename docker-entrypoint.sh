#!/bin/sh
set -e

# Without an APP_KEY, make one on the first start and keep it in the storage volume, so none is ever committed.
if [ -z "$APP_KEY" ]; then
    key_file=/app/storage/app/.app_key
    [ -s "$key_file" ] || (umask 077 && csv-importer key:generate --show > "$key_file")
    APP_KEY="$(cat "$key_file")"
    export APP_KEY
fi

exec csv-importer "$@"
