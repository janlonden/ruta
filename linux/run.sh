#!/bin/sh
# Starts the container with the checkout that holds this script mounted at /ruta. The
# cargo target folder and the crate registry live in Docker volumes, apart from the host's.
# With arguments it runs them as a command, otherwise it starts a shell.
#
# Each checkout builds into a target volume of its own, so a build in one git worktree never
# tests or overwrites another worktree's build. The main checkout, whose .git is a folder,
# keeps the volume ruta-linux-target. A worktree's volume is named after its folder.
# RUTA_LINUX_TARGET names another volume.
set -eu

checkout=$(cd "$(dirname "$0")/.." && pwd)
if [ -d "$checkout/.git" ]; then
    target=ruta-linux-target
else
    # A volume name allows letters, digits, '_', '.' and '-'.
    target=ruta-linux-target-$(basename "$checkout" | tr -c 'A-Za-z0-9_.\n-' '-')
fi
target=${RUTA_LINUX_TARGET:-$target}
docker=${DOCKER:-docker}
terminal=-i
[ -t 0 ] && terminal=-it

exec "$docker" run --rm "$terminal" --init \
    --name "${RUTA_CONTAINER:-ruta-linux}" \
    --shm-size=1g \
    -v "$checkout":/ruta \
    -v "$target":/target \
    -v ruta-linux-registry:/home/dev/.cargo/registry \
    ruta-linux "$@"
