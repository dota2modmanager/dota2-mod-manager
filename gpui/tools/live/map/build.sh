#!/bin/bash
# build.sh: the app in the fast "live" profile (Cargo.toml [profile.live]: 5-20 s after a small change).
# CARGO names another cargo (a wrapper that sets the toolchain); default `cargo`.
cd "$(dirname "$0")/../../.."
time (${CARGO:-cargo} build --profile live -p mm-gpui -p mm-render 2>&1 | grep -E "^(error|warning)|Finished" -A5 | head -40)
