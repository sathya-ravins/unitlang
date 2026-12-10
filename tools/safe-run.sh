#!/usr/bin/env bash
# Run a heavy command on the Mac's efficiency cores at low priority, with capped
# thread pools, so builds and training never make browsing stutter.
set -euo pipefail
export OMP_NUM_THREADS="${OMP_NUM_THREADS:-2}"
export MKL_NUM_THREADS="${MKL_NUM_THREADS:-2}"
export OPENBLAS_NUM_THREADS="${OPENBLAS_NUM_THREADS:-2}"
export TOKENIZERS_PARALLELISM=false
export PYTEST_ADDOPTS="${PYTEST_ADDOPTS:-}"
exec taskpolicy -b nice -n 15 "$@"
