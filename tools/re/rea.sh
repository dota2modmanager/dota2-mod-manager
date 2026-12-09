#!/usr/bin/env bash
# REA with its own Node 24.22, JDK 25 and Ghidra 12.2 (the system Node 24.17 is too old for it)
T=/c/Users/user/tools
export JAVA_HOME='C:\Users\user\tools\jdk-25.0.5.1+2' GHIDRA_INSTALL_DIR='C:\Users\user\tools\ghidra_12.2_PUBLIC' GHIDRA_HEADLESS_MAXMEM=12G
exec "$T/node-v24.22.3-win-x64/node.exe" "$T/rea/node_modules/rea-agents/scripts/rea.mjs" "$@"
