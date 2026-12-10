#!/usr/bin/env bash
# Start/stop the container runtime with hard caps (2 CPU, 4 GB RAM, 30 GB disk).
set -euo pipefail
case "${1:-status}" in
  up)
    colima status >/dev/null 2>&1 || colima start --cpu 2 --memory 4 --disk 30 --vm-type vz
    ;;
  down)
    colima stop
    ;;
  status)
    colima status || true
    ;;
  *)
    echo "usage: $0 up|down|status" >&2
    exit 2
    ;;
esac
