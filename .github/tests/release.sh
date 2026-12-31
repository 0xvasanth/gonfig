#!/usr/bin/env bash
# Exercise the release steps without accessing the registry or publishing a crate.
set -euo pipefail
cd "$(dirname "$0")/../.."

step() {
  ruby -ryaml -e 'puts YAML.load_file(".github/workflows/release.yml")
    .fetch("jobs").fetch(ARGV[0]).fetch("steps").find { |s| s["name"] == ARGV[1] }.fetch("run")' "$1" "$2"
}

validate=$(step validate "Check the tag against both package versions")
publish=$(step publish "Publish dependencies first and resume partial releases")
export GITHUB_OUTPUT=/dev/null
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name=="gonfig") | .version')
TAG="v$version" bash -eo pipefail -c "$validate"
for tag in v999.0.0 main; do
  if TAG="$tag" bash -eo pipefail -c "$validate"; then
    echo "Unexpectedly accepted $tag" >&2
    exit 1
  fi
done

# Stand in for the sparse index and record only publish calls.
curl() {
  case "$STATE:${!#}" in
    offline:*) return 22 ;;
    complete:*|partial:*/gonfig_derive) echo '{"vers":"0.1.13"}' ;;
    *) echo '{"vers":"0.1.12"}' ;;
  esac
}
cargo() {
  [[ "$1" == publish ]] || return 1
  echo "published ${!#}"
}
export -f curl cargo
attempt() {
  STATE="$1" TAG=v0.1.13 bash -eo pipefail -c "$publish" | sed -n 's/^published //p'
}
[[ "$(attempt fresh)" == $'gonfig_derive\ngonfig' ]]
[[ "$(attempt partial)" == gonfig ]]
[[ -z "$(attempt complete)" ]]
if attempt offline; then
  echo 'Index failure must abort publishing' >&2
  exit 1
fi
