#!/bin/sh
# Single-container dual-process entrypoint:
#  - agent-cassette (core, background): registers its endpoint in the
#    /tmp file registry used by service discovery
#  - agent-cassette-web (foreground): discovers the core via that registry
# Both share the same euid so the shared runtime root matches.
set -e

cleanup() {
    kill "$CORE_PID" 2>/dev/null || true
}
trap cleanup EXIT INT TERM

agent-cassette &
CORE_PID=$!

# Wait for the core control plane to come up so the UI never proxies to
# a half-started backend.
for i in $(seq 1 50); do
    if curl -sf -o /dev/null http://127.0.0.1:28652/internal/policy; then
        break
    fi
    sleep 0.2
done

exec agent-cassette-web \
    --listen "${AGENT_CASSETTE_WEB_ADDR:-0.0.0.0:8081}" \
    --dist /app/web/dist
