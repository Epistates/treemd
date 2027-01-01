#!/usr/bin/env bash
# Check that no crate version new to Cargo.lock was published in the last
# seven days.
#
# Usage: scripts/dependency-cooldown.sh [BASE]
#
# BASE is the commit to compare with, the last release tag by default. Every
# crates.io version in Cargo.lock that BASE's Cargo.lock does not have is
# looked up in the crates.io index, which records when each was published.
# With no BASE and no tag, every version is looked up.
#
# A compromised release of someone else's crate is usually found and yanked
# within days, so a release waits a week for each new version. The crates we
# publish ourselves are exempt. A version taken early, a security fix or one
# whose changes have been read, is listed in `reviewed` below, with the
# reason in the commit that adds it. COOLDOWN_ALLOW adds more for one run.
# Both take `name@version`, several separated by spaces.
#
# Needs curl and jq.
set -euo pipefail

days=7
# The crates Epistates publishes, as shell patterns.
own='turbovault-* opensesame'
reviewed='toml_parser@1.1.7+spec-1.1.0 serde_json@1.0.157 latex-to-unicode@0.1.1'
allowed="$reviewed ${COOLDOWN_ALLOW:-}"

cd "$(dirname "$0")/.."

base=${1:-$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null || true)}

# `name version` for every crates.io package of the lockfile on stdin.
registry_versions() {
    awk -F'"' '
        /^name = /    { name = $2 }
        /^version = / { version = $2 }
        /^source = "registry\+https:\/\/github\.com\/rust-lang\/crates\.io-index"/ {
            print name, version
        }
    ' | sort -u
}

# Where the index keeps a crate, by the length of its name.
index_path() {
    local name
    name=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    case ${#name} in
        1) echo "1/$name" ;;
        2) echo "2/$name" ;;
        3) echo "3/${name:0:1}/$name" ;;
        *) echo "${name:0:2}/${name:2:2}/$name" ;;
    esac
}

matches_any() {
    local value=$1 pattern
    shift
    for pattern in "$@"; do
        # shellcheck disable=SC2254
        case $value in
            $pattern) return 0 ;;
        esac
    done
    return 1
}

current=$(registry_versions < Cargo.lock)
if [ -n "$base" ]; then
    before=$(git show "$base:Cargo.lock" | registry_versions)
    new=$(comm -23 <(echo "$current") <(echo "$before"))
else
    new=$current
fi

checked=0
young=0
while read -r name version; do
    [ -n "$name" ] || continue
    # shellcheck disable=SC2086
    if matches_any "$name" $own || matches_any "$name@$version" $allowed; then
        continue
    fi
    checked=$((checked + 1))

    published=$(curl -fsS --retry 2 -A "dependency-cooldown-check" \
        "https://index.crates.io/$(index_path "$name")" \
        | jq -r --arg version "$version" 'select(.vers == $version) | .pubtime // empty')
    if [ -z "$published" ]; then
        echo "$name $version: the index has no publish time for it" >&2
        young=$((young + 1))
        continue
    fi

    clears=$(jq -rn --arg published "$published" --argjson days "$days" '
        ($published | fromdateiso8601) + $days * 86400
        | if . > now then todate else empty end')
    if [ -n "$clears" ]; then
        echo "$name $version was published $published, under $days days ago. It clears $clears." >&2
        young=$((young + 1))
    fi
done <<< "$new"

if [ "$young" -ne 0 ]; then
    echo "dependency cooldown: $young of $checked new crate versions did not pass" >&2
    exit 1
fi
echo "dependency cooldown: $checked new crate versions since ${base:-the start}, all at least $days days old"
