#!/usr/bin/env bash
# The whole test suite, with its test programs run side by side.
#
# `cargo test` runs each test program (the library's unit tests, then each
# file in core/tests) one after another, so the suite takes as long as all of
# them added up. This builds them all once, then runs several at a time,
# the slowest first, so it takes about as long as the slowest one.
#
#   scripts/test-fast.sh              # everything
#   scripts/test-fast.sh -j 4         # at most 4 programs at once
#   scripts/test-fast.sh porter       # only programs whose name has "porter"
#   scripts/test-fast.sh -x flutter   # all but those whose name has "flutter"
#
# Each program's output goes to target/test-fast/<name>.log. It ends with each
# program's result and time, and exits non-zero if any failed. The times are
# kept in target/test-fast/times, so the next run starts the slowest first.
#
# The porter's tests remember the packages that passed and don't port them
# again until the elysium binary or the package changes (a rerun after a
# flake or a docs fix skips them): ELY_PORT_CACHE=0 ports them all again.
set -uo pipefail

jobs=""
filter=""
skip=""
while [ $# -gt 0 ]; do
    case "$1" in
        -j) jobs="$2"; shift 2 ;;
        -x) skip="$2"; shift 2 ;;
        -j*) jobs="${1#-j}"; shift ;;
        -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) filter="$1"; shift ;;
    esac
done
if [ -z "$jobs" ]; then
    cpus=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)
    # Each program already runs its own tests on several threads.
    jobs=$(( cpus / 2 > 2 ? cpus / 2 : 2 ))
fi

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
target=${CARGO_TARGET_DIR:-$root/target}
logs="$target/test-fast"
mkdir -p "$logs"
list="$logs/programs"

echo "Building the test programs..."
# The same programs `cargo test` builds in CI: every crate of the workspace.
if ! cargo test --workspace --no-run --message-format=json-render-diagnostics < /dev/null 2> "$logs/build.log" \
    | jq -r 'select(.reason == "compiler-artifact" and .profile.test == true and .executable != null)
             | (if .target.kind[0] == "test" then .target.name else "\(.target.name)-\(.target.kind[0])" end) as $n
             | "\($n)\t\(.executable)\t\(.manifest_path)"' > "$list.all"; then
    cat "$logs/build.log" >&2
    echo "The test programs didn't build." >&2
    exit 1
fi

# The slowest first, by the times the last run kept.
times="$logs/times"
touch "$times"
: > "$list"
while IFS=$'\t' read -r name exe manifest; do
    if [ -n "$skip" ] && [[ "$name" == *"$skip"* ]]; then
        echo "Not run: $name"
        continue
    fi
    case "$name" in *"$filter"*) ;; *) continue ;; esac
    t=$(awk -F'\t' -v n="$name" '$1 == n { print $2 }' "$times" | tail -1)
    printf '%s\t%s\t%s\t%s\n' "${t:-9999}" "$name" "$exe" "$(dirname "$manifest")" >> "$list"
done < "$list.all"
sort -t$'\t' -k1,1 -rn "$list" -o "$list"
count=$(wc -l < "$list" | tr -d ' ')
[ "$count" -gt 0 ] || { echo "No test program's name has \"$filter\"." >&2; exit 1; }
# What core/.cargo/config.toml gives the tests when `cargo test` runs them
# (Cargo reads it only from core/, and here the programs run directly).
export ELYSIUM_NATIVE_BUILDS="${ELYSIUM_NATIVE_BUILDS:-3}"
echo "Running $count test programs, $jobs at a time..."

# One program: run it where cargo would (its package's folder), keep its
# output, and write "name<TAB>seconds<TAB>ok|FAILED".
run_one() {
    IFS=$'\t' read -r _ name exe dir <<< "$1"
    local log="$2/$name.log" start end status
    start=$(date +%s)
    (cd "$dir" && "$exe" -q < /dev/null) > "$log" 2>&1
    status=$?
    end=$(date +%s)
    if [ $status -eq 0 ]; then
        printf '%s\t%s\tok\n' "$name" $(( end - start ))
    else
        printf '%s\t%s\tFAILED\n' "$name" $(( end - start ))
    fi
}
export -f run_one

start=$(date +%s)
results="$logs/results"
tr '\n' '\0' < "$list" | xargs -0 -P "$jobs" -I{} bash -c 'run_one "$1" "$2"' _ {} "$logs" > "$results"
wall=$(( $(date +%s) - start ))

cut -f1,2 "$results" > "$times"
sort -t$'\t' -k2,2 -rn "$results" | awk -F'\t' '{ printf "  %-7s %5ss  %s\n", $3, $2, $1 }'
failed=$(awk -F'\t' '$3 != "ok"' "$results" | wc -l | tr -d ' ')
if [ "$failed" -gt 0 ]; then
    echo
    awk -F'\t' '$3 != "ok" { print $1 }' "$results" | while read -r name; do
        echo "---- $name ($logs/$name.log)"
        grep -E "^---- |panicked|FAILED|failed on" "$logs/$name.log" | head -20
    done
    echo
    echo "$failed of $count test programs failed, in ${wall}s."
    exit 1
fi
echo "All $count test programs passed, in ${wall}s."
