# Ruta on Windows

`install.ps1` in the repo root installs a release, and `.github/workflows/release.yml` builds it. `docs/adr/0006-a-windows-release-with-a-powershell-install-script.md` has the reasons. This folder holds the icon of `ruta.exe`.

## The icon and the version

`build.rs` compiles `icon.ico` and a version block into `ruta.exe` when the target is Windows, through the build dependency `embed-resource`. Explorer, the taskbar and the Start menu shortcut show the icon, and GPUI loads it as the window icon by its resource ID 1. The file's properties and Task Manager show the name "Ruta" and the version from `Cargo.toml`, so a release needs no version change in this folder.

On Windows the resource compiler is `rc.exe` from the Windows SDK, which the Visual Studio Build Tools install. A cross-check from macOS or Linux needs `llvm-rc`, as GPUI's own build script does.

## Making icon.ico

`icon.ico` is `macos/icon.png` at 16, 24, 32 and 48 pixels for lists and small icons, and at 256 pixels for large icons, each stored as a PNG image. `macos/icon.png` is `macos/icon.svg` drawn by a browser, and `macos/README.md` says why the PNG file is the source. The macOS icon leaves a margin of 100 pixels around its plate, and a Windows icon fills its square, so `sips` keeps the middle 832 pixels, which hold the plate and its outline.

A change to the macOS icon needs a new `icon.ico`. On a Mac, from the repo root, `sips` (part of macOS) crops and scales the PNG file, and Pillow (`pip install pillow`) packs the five sizes:

```sh
folder=$(mktemp -d)
sips -c 832 832 macos/icon.png --out "$folder/plate.png" >/dev/null
for size in 16 24 32 48 256; do
    sips -z "$size" "$size" "$folder/plate.png" --out "$folder/$size.png" >/dev/null
done
python3 - "$folder" <<'EOF'
import sys
from PIL import Image
sizes = [16, 24, 32, 48, 256]
images = [Image.open(f"{sys.argv[1]}/{size}.png") for size in sizes]
images[-1].save("windows/icon.ico", sizes=[(size, size) for size in sizes], append_images=images[:-1])
EOF
```
