#!/bin/bash
# Installs the Debian packages named that this machine does not have, and asks no mirror when it has
# them all: a runner's image carries most of what the workflows need, and `apt-get update` alone takes
# up to a minute of a check that is otherwise a few.
#
# apt drops a mirror that stops answering after 30 s and tries another. The step that calls this has a
# timeout-minutes of its own (test/workflows.test.js).
set -euo pipefail

missing=()
for name in "$@"; do
  [ "$(dpkg-query -W -f='${db:Status-Status}' "$name" 2>/dev/null)" = installed ] || missing+=("$name")
done
if [ "${#missing[@]}" -eq 0 ]; then
  echo "all here already: $*"
  exit 0
fi
echo "to install: ${missing[*]}"
sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 update
sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 install -y "${missing[@]}"
