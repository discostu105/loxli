#!/bin/bash
set -eu
[[ "$PORT" =~ ^[0-9]+$ ]]
sed "s/@PORT@/$PORT/g" /opt/demo/nginx.conf >/tmp/demo.conf
env -i HOME=/tmp PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 LOX_DEMO_LISTEN=127.0.0.1:8490 LOX_DEMO=people web-demo web::tests::demo --exact --ignored --nocapture &
env -i HOME=/tmp PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 ttyd -i 127.0.0.1 -p 7681 -b /tui -O -W -m 5 timeout -k 3s 15m loxli tui --demo &
nginx -c /tmp/demo.conf -g 'daemon off;' &
trap 'kill $(jobs -pr) 2>/dev/null || true' EXIT
wait -n
exit 1
