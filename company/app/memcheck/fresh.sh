#!/bin/sh
# Closes the editor tabs of the test's Edge, opens the page again in a new tab, finds its renderer.
# Usage: fresh.sh [url] [seconds to wait]
cd "$(dirname "$0")"
EP=${EDGE_PORT:-4470}; GP=${ENGINE_PORT:-4460}
for id in $(curl -s -m 5 http://127.0.0.1:$EP/json | python -c "import sys,json;[print(t['id']) for t in json.load(sys.stdin) if t['type']=='page' and t['url'].startswith('http://127.0.0.1:$GP')]"); do curl -s -m 5 http://127.0.0.1:$EP/json/close/$id >/dev/null; done
sleep 1
node nav.js "${1:-http://127.0.0.1:$GP/?key=dev}" >/dev/null
sleep ${2:-8}
node ident.js
