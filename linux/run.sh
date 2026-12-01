#!/bin/sh
# Starts the container with the checkout that holds this script mounted at /ruta. The
# cargo target folder and the crate registry live in Docker volumes, apart from the host's.
# With arguments it runs them as a command, otherwise it starts a shell.
set -eu

checkout=$(cd "$(dirname "$0")/.." && pwd)
docker=${DOCKER:-docker}
terminal=-i
[ -t 0 ] && terminal=-it

exec "$docker" run --rm "$terminal" --init \
    --name "${RUTA_CONTAINER:-ruta-linux}" \
    --shm-size=1g \
    -v "$checkout":/ruta \
    -v ruta-linux-target:/target \
    -v ruta-linux-registry:/home/dev/.cargo/registry \
    ruta-linux "$@"
