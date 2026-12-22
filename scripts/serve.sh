#!/usr/bin/env bash
# Serves ./dist on the local network. Open http://<this-mac's-ip>:8080 on
# the phone (same Wi-Fi) to try a build before pushing it.
set -euo pipefail
cd "$(dirname "$0")/../dist"
ip=$(ipconfig getifaddr en0 2>/dev/null || hostname -I 2>/dev/null | cut -d' ' -f1 || echo localhost)
echo "http://$ip:8080"
exec python3 -m http.server 8080 --bind 0.0.0.0
