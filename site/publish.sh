#!/bin/sh
# Builds the site at https://janlonden.github.io/ruta/ into the branch gh-pages. GitHub Pages
# serves that branch. The images come from site/shots, which site/shots.sh --gif makes, so main
# holds no images and its clones stay small. Each run replaces gh-pages with one commit with no
# parent, so old images leave the history too. It changes no file and no index of the checkout,
# and it never pushes: it prints the push for the user.
#
#     site/publish.sh [shots folder]
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
shots=${1:-$root/site/shots}
for image in ruta.gif share.png; do
    if [ ! -f "$shots/$image" ]; then
        echo "publish.sh: $shots/$image is missing. Run site/shots.sh --gif first." >&2
        exit 1
    fi
done

build=$(mktemp -d)
index=$(mktemp)
trap 'rm -rf "$build" "$index"' EXIT
mkdir "$build/images"
cp "$root/site/index.html" "$root/site/style.css" "$build/"
cp "$root/macos/icon.svg" "$shots/ruta.gif" "$shots/share.png" "$build/images/"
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
