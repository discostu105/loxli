#!/bin/bash
set -eu
bash /opt/demo/start.sh &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
url=http://127.0.0.1:$PORT
for i in {1..45}; do
    if curl -fs --max-time 2 "$url/api/house" >/dev/null; then break; fi
    kill -0 "$pid"
    sleep 1
done
curl -fsS "$url/api/house" | grep -q '"controls"'
curl -fsS "$url/" >/dev/null
curl -fsS "$url/tui/" >/dev/null
test "$(curl -s -o /dev/null -w '%{http_code}' -X POST "$url/api/save")" = 405
