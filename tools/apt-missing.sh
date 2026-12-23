#!/bin/bash
# Installs the Debian packages named that this machine does not have, and asks no mirror when it has
# them all: a runner's image carries most of what the workflows need, and `apt-get update` alone takes
# up to a minute of a check that is otherwise a few.
#
# apt drops a mirror that stops answering after 30 s and tries another, and a slow one is left below. The step that calls this has a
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
get() {
  sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 update &&
    sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 -o DPkg::Lock::Timeout=60 install -y "${missing[@]}"
}
export -f get
export names="${missing[*]}"
# A mirror that answers at a few KB a second never times out by apt's own rule: on 2026-12-23 the one
# beside the runners held two checks for ten minutes each. After three, Ubuntu's own is asked.
if ! timeout -k 10 180 bash -c 'read -ra missing <<< "$names"; get'; then
  echo "::warning::the runner's Ubuntu mirror is too slow, asking archive.ubuntu.com"
  sudo pkill -x apt-get || true
  sudo dpkg --configure -a
  grep -rlE 'azure\.archive\.ubuntu\.com' /etc/apt | sudo xargs -r sed -i 's/azure\.archive\.ubuntu\.com/archive.ubuntu.com/g' || true
  get
fi
