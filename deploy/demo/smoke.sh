#!/bin/bash
set -eu
bash /opt/demo/start.sh &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
url=http://127.0.0.1:$PORT
for _ in {1..45}; do
    if curl -fs --max-time 2 "$url/api/house" >/dev/null; then break; fi
    kill -0 "$pid"
    sleep 1
done
curl -fsS "$url/api/house" | grep -q '"controls"'
curl -fsS "$url/" >/dev/null
curl -fsS "$url/tui/" >/dev/null
test "$(curl -fsS "$url/version")" = "$(cat /opt/demo/version)"
# every page has something to show
for page in devices users messages energy backups draft blocks; do
    curl -fsS "$url/api/$page" >/dev/null
done
test "$(curl -s -o /dev/null -w '%{http_code}' -X POST "$url/api/save")" = 405
curl -fsS "$url/source" >/dev/null
for endpoint in files language/check; do
    curl -fsS -H "Origin: $url" -H 'Sec-Fetch-Site: same-origin' \
        -H 'Content-Type: application/json' -d '{}' "$url/api/$endpoint" > /tmp/response.json
    grep -q '"revision"' /tmp/response.json
done
grep -q '"problems"' /tmp/response.json
test "$(curl -s -o /dev/null -w '%{http_code}' -X POST "$url/api/language/rename")" = 405
test "$(curl -s -o /dev/null -w '%{http_code}' -X PUT "$url/api/edit")" = 405
curl -fsS "$url/changes" >/dev/null
curl -fsS "$url/api/saves?limit=30" >/dev/null
for auto in true false; do
    curl -fsS -H "Origin: $url" -H 'Sec-Fetch-Site: same-origin' \
        -H 'Content-Type: application/json' -d "{\"auto\":$auto}" \
        "$url/api/outside/check" > /tmp/outside.json
    grep -Eq '"checked":[0-9]+' /tmp/outside.json
done
for endpoint in outside outside/app saves/example/undo; do
    test "$(curl -s -o /dev/null -w '%{http_code}' -X POST "$url/api/$endpoint")" = 405
done
