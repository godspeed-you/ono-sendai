#!/bin/bash
# Runs the scripted, redirected and external-command scenarios of case 558 with the `ono` on PATH
# and writes what each one produced into the directory $1. The caller sets the environment.
# The files under expected/ are what `ono` 0.6.6 wrote here, before the v0.7 tranche (ADR-1279);
# table.out was added later and written by the same 0.6.6 build (FINAL-TST S4).
# A legitimate change moves a file in its own commit, with its ADR: missing.err and nocmd.err
# read `ono: error:` and label the target and the help since ADR-1236 (v0.7 §26.2).
set -u
out="$1"; here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"; cd "$here"
ono --no-config script.ono > "$out/script.out" 2> "$out/script.err"; echo "status=$?" >> "$out/script.out"
ono --no-config -c 'false' > "$out/false.out" 2>&1; echo "status=$?" >> "$out/false.out"
ono --no-config -c 'get file /no/such/file' > "$out/missing.out" 2> "$out/missing.err"; echo "status=$?" >> "$out/missing.out"
ono --no-config -c 'no-such-command-anywhere' > "$out/nocmd.out" 2> "$out/nocmd.err"; echo "status=$?" >> "$out/nocmd.out"
ono --no-config -c "/bin/printf 'a\\033[31mred\\033[0m\\001\\n'" > "$out/raw.out" 2>&1; echo "status=$?" >> "$out/raw.out"
printf '[{"a": 1}, {"a": null}]' | ono --no-config -c 'from json | where a != null | to json' > "$out/stdin.out" 2>&1; echo "status=$?" >> "$out/stdin.out"
ono --no-config -c 'echo piped' | cat > "$out/pipe.out"
# A result drawn as a table, redirected: the human rendering a script's log keeps (FINAL-TST S4).
ono --no-config -c 'echo "[{\"name\": \"alpha\", \"size\": 1258292, \"note\": null, \"ok\": true}, {\"name\": \"beta\", \"size\": 0, \"note\": \"x\", \"ok\": false}]" | from json' > "$out/table.out" 2>&1; echo "status=$?" >> "$out/table.out"
