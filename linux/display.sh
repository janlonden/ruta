#!/bin/sh
# Starts a display server without a screen in the background and waits until it accepts
# clients. `ruta-display x11` starts Xvfb on :99. `ruta-display wayland` starts sway with
# its headless backend on the socket wayland-1. Either way the script prints the variables
# a client needs.
set -eu

case "${1:-}" in
x11)
    Xvfb :99 -screen 0 1280x800x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
    for _ in $(seq 50); do
        xdpyinfo -display :99 >/dev/null 2>&1 && break
        sleep 0.1
    done
    echo "DISPLAY=:99"
    ;;
wayland)
    mkdir -p /tmp/sway
    cat >/tmp/sway/config <<'CONFIG'
output HEADLESS-1 resolution 1280x800 position 0 0
default_border pixel 1
focus_follows_mouse no
xwayland disable
CONFIG
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
        sway --config /tmp/sway/config >/tmp/sway.log 2>&1 &
    for _ in $(seq 50); do
        [ -S "$XDG_RUNTIME_DIR/wayland-1" ] && break
        sleep 0.1
    done
    echo "WAYLAND_DISPLAY=wayland-1"
    echo "SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock)"
    ;;
*)
    echo "usage: ruta-display x11|wayland" >&2
    exit 2
    ;;
esac
