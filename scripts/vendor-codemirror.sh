#!/usr/bin/env bash
# Fetches the CodeMirror 6 packages that the markdown editor of the web app
# uses, into crates/cairn-serve/web/vendor/node_modules/. The build bundles
# them from there with esbuild, so no build runs npm.
#
# Usage, from any directory:
#
#     scripts/vendor-codemirror.sh            # the versions listed below
#     scripts/vendor-codemirror.sh --latest   # the latest release of each
#
# With --latest, the script reads the dependencies of each package from the
# npm registry and prints the versions, to paste into PACKAGES. It needs
# only bash, curl, sha256sum, base64, and od. Each file comes from jsDelivr,
# which serves the files of the npm packages, and the script checks the
# SHA-256 of each file against the hash that jsDelivr lists.

set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
target="$repo/crates/cairn-serve/web/vendor/node_modules"

# The packages, with the packages they need. Keep the list in step with
# crates/cairn-serve/web/vendor/README.md.
PACKAGES=(
  @codemirror/autocomplete@6.20.4
  @codemirror/commands@6.11.2
  @codemirror/lang-css@6.3.1
  @codemirror/lang-html@6.4.12
  @codemirror/lang-javascript@6.2.5
  @codemirror/lang-markdown@6.5.3
  @codemirror/language@6.13.1
  @codemirror/lint@6.9.8
  @codemirror/search@6.7.3
  @codemirror/state@6.7.6
  @codemirror/streamparser@6.0.0
  @codemirror/view@6.44.2
  @lezer/common@1.5.7
  @lezer/css@1.3.9
  @lezer/highlight@1.2.5
  @lezer/html@1.3.13
  @lezer/javascript@1.5.7
  @lezer/lr@1.4.13
  @lezer/markdown@1.8.3
  @marijn/find-cluster-break@1.0.4
  crelt@1.0.7
  style-mod@4.1.5
  w3c-keyname@2.2.8
)

# The packages that the editor imports. --latest starts from them.
ROOTS=(
  @codemirror/commands @codemirror/lang-markdown @codemirror/language
  @codemirror/search @codemirror/state @codemirror/view @lezer/highlight
  @lezer/markdown
)

latest() {
  declare -A seen=()
  local queue=("${ROOTS[@]}")
  while ((${#queue[@]} > 0)); do
    local name="${queue[0]}"
    queue=("${queue[@]:1}")
    [[ -n "${seen[$name]:-}" ]] && continue
    local meta
    meta="$(curl -sf "https://registry.npmjs.org/${name/\//%2f}/latest")"
    seen[$name]="$(grep -o '"version":"[^"]*"' <<<"$meta" | head -1 | cut -d'"' -f4)"
    local deps
    deps="$(grep -o '"dependencies":{[^}]*}' <<<"$meta" | head -1 | grep -o '"[^"]*":"' | cut -d'"' -f2 | grep -v '^dependencies$' || true)"
    for dep in $deps; do
      queue+=("$dep")
    done
  done
  for name in "${!seen[@]}"; do
    echo "  $name@${seen[$name]}"
  done | sort
}

# True for a file that the browser bundle needs: the ES modules, their
# types, the package file, and the license. The rest is for Node or for the
# build of the package. Two packages keep their ES modules in src/.
keep() {
  local name="$1" file="$2"
  case "$file" in
    /package.json | /LICENSE*) return 0 ;;
    *.cjs | *.d.cts | *.map | *config.js | /build.js | /bin/* | /test/*) return 1 ;;
    /src/*) [[ "$name" == "style-mod" || "$name" == "@marijn/find-cluster-break" ]] || return 1 ;;
  esac
  [[ "$file" == *.js || "$file" == *.d.ts ]]
}

if [[ "${1:-}" == "--latest" ]]; then
  latest
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for package in "${PACKAGES[@]}"; do
  name="${package%@*}"
  version="${package##*@}"
  echo "Fetching $name $version..."
  listing="$(curl -sf "https://data.jsdelivr.com/v1/packages/npm/$name@$version?structure=flat")"
  paste -d' ' \
    <(grep -o '"name": "/[^"]*"' <<<"$listing" | cut -d'"' -f4) \
    <(grep -o '"hash": "[^"]*"' <<<"$listing" | cut -d'"' -f4) |
    while read -r file hash; do
      keep "$name" "$file" || continue
      out="$work/$name$file"
      mkdir -p "$(dirname "$out")"
      curl -sf "https://cdn.jsdelivr.net/npm/$name@$version$file" -o "$out"
      got="$(sha256sum "$out" | cut -d' ' -f1)"
      want="$(base64 -d <<<"$hash" | od -An -tx1 | tr -d ' \n')"
      if [[ "$got" != "$want" ]]; then
        echo "The SHA-256 of $name$file does not match. Nothing is changed." >&2
        exit 1
      fi
    done
done

rm -rf "$target"
mkdir -p "$(dirname "$target")"
mv "$work" "$target"
trap - EXIT
echo "Wrote $target"
