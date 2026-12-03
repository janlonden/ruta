# A Linux desktop without a screen, for building, testing and driving Ruta.
# linux/README.md says how to build and run it.
FROM debian:trixie

RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential ca-certificates clang cmake curl git pkg-config \
        libfontconfig-dev libfreetype-dev \
        libvulkan-dev libwayland-dev libx11-dev libx11-xcb-dev libxcb1-dev \
        libxkbcommon-dev libxkbcommon-x11-dev \
        mesa-vulkan-drivers vulkan-tools \
        xvfb xauth x11-utils x11-xserver-utils xdotool xclip imagemagick \
        sway grim wtype wl-clipboard \
        fonts-dejavu-core fonts-jetbrains-mono \
        bash zsh vim htop procps psmisc less file \
    && rm -rf /var/lib/apt/lists/*

# A user as on a desktop, so the tests and the app do not run as root.
RUN useradd --create-home --shell /bin/bash dev \
    && mkdir -p /target /home/dev/.cargo/registry /run/user/1000 \
    && chown dev:dev /target /home/dev/.cargo /home/dev/.cargo/registry /run/user/1000 \
    && chmod 700 /run/user/1000
USER dev

ENV PATH=/home/dev/.cargo/bin:/usr/local/bin:/usr/bin:/bin \
    CARGO_TARGET_DIR=/target \
    XDG_RUNTIME_DIR=/run/user/1000 \
    SHELL=/bin/bash
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal \
    --component clippy

COPY display.sh /usr/local/bin/ruta-display

WORKDIR /ruta
