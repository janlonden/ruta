# Linux in a container

`Dockerfile` builds a Debian image with Rust, GPUI's build dependencies, Mesa's software Vulkan driver (lavapipe), Xvfb, sway, and tools that type keys and take screenshots. It runs Ruta under X11 and Wayland without a screen. The container mounts only this checkout. The cargo target folder and the crate registry live in Docker volumes, so they stay apart from the host's `target/`. Every checkout shares the registry volume `ruta-linux-registry`. The target volume is one per checkout, so a build in one git worktree never tests or overwrites the build of another: the main checkout uses `ruta-linux-target`, and a worktree uses `ruta-linux-target-<folder>`, after the name of its folder. `RUTA_LINUX_TARGET=<volume>` gives `linux/run.sh` another volume. A new target volume builds GPUI from the start, which takes a few minutes. After you remove a worktree, remove its volume with `docker volume rm ruta-linux-target-<folder>`.

## Build and test

    docker build -t ruta-linux linux
    linux/run.sh cargo test
    linux/run.sh cargo build --release

`linux/run.sh` with no arguments starts a shell in `/ruta`. The commands below run in that shell, or in a second shell from `docker exec -it ruta-linux bash`.

## Run the app under X11

    ruta-display x11
    DISPLAY=:99 /target/release/ruta &
    DISPLAY=:99 xdotool type 'echo hi'
    DISPLAY=:99 xdotool key Return ctrl+shift+t
    DISPLAY=:99 xdotool mousemove 490 400 mousedown 1 mousemove 300 400 mouseup 1
    DISPLAY=:99 import -window root /tmp/x11.png
    DISPLAY=:99 xclip -o -selection clipboard

Xvfb has no window manager. Windows have no frames, open at the same place, and `cx.active_window()` may name a window that is not the one on top.

## Run the app under Wayland

    ruta-display wayland
    WAYLAND_DISPLAY=wayland-1 /target/release/ruta &
    WAYLAND_DISPLAY=wayland-1 wtype -s 250 'echo hi' -k Return
    WAYLAND_DISPLAY=wayland-1 wtype -s 250 -M ctrl -M shift -k t -m shift -m ctrl
    WAYLAND_DISPLAY=wayland-1 grim /tmp/wayland.png
    WAYLAND_DISPLAY=wayland-1 wl-paste

Unset `DISPLAY` first if Xvfb runs too, or GPUI may pick X11. Each `wtype` run uploads a new keymap, and keys sent right after it get lost, so give it `-s 250` and send a whole line with its Return in one run. wtype calls Super `logo`.

Sway's headless backend has no pointer. `vptr` adds a virtual one and reads commands from stdin, with positions on the 1280 by 800 output:

    cargo build --release --manifest-path linux/vptr/Cargo.toml
    printf 'move 490 300\ndown\nmove 300 300\nup\n' | WAYLAND_DISPLAY=wayland-1 /target/release/vptr
    printf 'move 50 785\nclick\n' | WAYLAND_DISPLAY=wayland-1 /target/release/vptr

The window may lose the keyboard when `vptr` exits. Click it again before typing.

## What a container can't show

The GPU path (lavapipe draws on the CPU), input methods, the clipboard of a real desktop, the light or dark setting of the desktop (no portal runs here, so the app stays light), window placement by a desktop's window manager, and font rendering with the desktop's fonts.

## Architecture

The image has the architecture of the machine that builds it. On a Mac with Apple Silicon it is aarch64 Linux, which the Mac runs without emulation, so `linux/run.sh cargo test` and the Linux part of `./check.sh` build and test the aarch64 build, the window tests included. `docker image inspect ruta-linux --format '{{.Architecture}}'` prints the image's architecture. To build the image for a given platform:

    docker build --platform linux/arm64 -t ruta-linux linux
    docker build --platform linux/amd64 -t ruta-linux-amd64 linux

On Apple Silicon an amd64 container runs under Docker Desktop's emulation, and a build of Ruta in it takes several times as long as in the arm64 one. CI's `ubuntu-22.04` job already tests x86_64. `linux/run.sh` names the image `ruta-linux`, and its target volumes hold aarch64 builds, so the amd64 image needs a `docker run` with a target volume of its own:

    docker run --rm -i --init --platform linux/amd64 --shm-size=1g -v "$PWD":/ruta -v ruta-linux-target-amd64:/target -v ruta-linux-registry:/home/dev/.cargo/registry ruta-linux-amd64 cargo test --locked
