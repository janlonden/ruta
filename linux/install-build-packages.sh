#!/bin/sh
# Installs the packages that building Ruta needs on Ubuntu: the build dependencies from
# linux/Dockerfile, without the tools that drive the app. The release and check workflows
# run it. Arguments name more packages to install with them.
set -eu

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    clang cmake pkg-config \
    libfontconfig-dev libfreetype-dev \
    libvulkan-dev libwayland-dev libx11-dev libx11-xcb-dev libxcb1-dev \
    libxkbcommon-dev libxkbcommon-x11-dev \
    "$@"
