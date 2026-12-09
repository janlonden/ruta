#!/bin/sh
# Builds the site at https://janlonden.github.io/ruta/ into the branch gh-pages. GitHub Pages
# serves that branch. The images come from site/shots, which site/shots.sh --gif makes, so main
# holds no images and its clones stay small. The one exception is site/claude-waits.png, a frame of
# an earlier GIF where a real Claude Code session waits: which agent finishes first differs on each
# run, so no frame of a new GIF has the dot in a known place. Each run replaces gh-pages with one
# commit with no parent, so old images leave the history too. It changes no file and no index of the checkout,
# and it never pushes: it prints the push for the user.
#
#     site/publish.sh [shots folder]
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
shots=${1:-$root/site/shots}
images="ruta.gif share.png preview-diff-light.png preview-diff-dark.png ended-mark-light.png
    ended-mark-dark.png command-palette-light.png command-palette-dark.png"
for image in $images; do
    if [ ! -f "$shots/$image" ]; then
        echo "publish.sh: $shots/$image is missing. Run site/shots.sh --gif first." >&2
        exit 1
    fi
done

# The page names the version in its text, so a release that forgets the page stops here.
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)
if ! grep -q "Ruta $version," "$root/site/index.html" || ! grep -q "releases/tag/v$version\"" "$root/site/index.html" ||
    ! grep -q ">Version $version<" "$root/site/index.html"; then
    echo "publish.sh: site/index.html doesn't name version $version of Cargo.toml in its footer, its release link and the link's text." >&2
    exit 1
fi

build=$(mktemp -d)
index=$(mktemp)
trap 'rm -rf "$build" "$index"' EXIT
mkdir "$build/images"
cp "$root/site/index.html" "$root/site/style.css" "$build/"
cp "$root/macos/icon.svg" "$root/site/logo.svg" "$root/site/claude-waits.png" "$build/images/"
for image in $images; do
    cp "$shots/$image" "$build/images/"
done
cat > "$build/sitemap.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://janlonden.github.io/ruta/</loc></url>
</urlset>
EOF
# Pages would otherwise run Jekyll over the files.
touch "$build/.nojekyll"

# A separate index file and work tree build the commit without touching the checkout's own.
rm -f "$index"
git_dir=$(git -C "$root" rev-parse --absolute-git-dir)
(cd "$build" && GIT_INDEX_FILE=$index git --git-dir="$git_dir" --work-tree=. add -A .)
tree=$(GIT_INDEX_FILE=$index git --git-dir="$git_dir" write-tree)
source=$(git -C "$root" rev-parse --short HEAD)
commit=$(git -C "$root" commit-tree "$tree" -m "The site, built from $source")
git -C "$root" update-ref refs/heads/gh-pages "$commit"

echo "gh-pages is $commit, built from $source:"
git -C "$root" ls-tree -r --name-only gh-pages | sed 's/^/    /'
echo "Push it with:"
echo "    git -C $root push --force origin gh-pages"
