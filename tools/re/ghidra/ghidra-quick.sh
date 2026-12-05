#!/usr/bin/env bash
# ghidra-quick.sh import <dll> <project>      : one-time import without analysis
# ghidra-quick.sh decompile <project> <dllname> <out.c> <addr...>
H='C:\Users\user\Tools\ghidra-home'
export JAVA_HOME='C:\Users\user\Tools\jdk-25.0.5.1+2' GHIDRA_HEADLESS_MAXMEM=6G APPDATA="$H\roaming" LOCALAPPDATA="$H\local" _JAVA_OPTIONS="-Duser.home=$H -Djava.io.tmpdir=$H\tmp"
GH='C:\Users\user\Tools\ghidra_12.2_PUBLIC\support\analyzeHeadless.bat'; PD='C:\Users\user\Tools\ghidra-projects'
case "$1" in
  import) cmd //c "$GH" "$PD" "$3" -import "$2" -overwrite -noanalysis ;;
  decompile) p=$2 n=$3 o=$4; shift 4; cmd //c "$GH" "$PD" "$p" -process "$n" -noanalysis -scriptPath 'C:\Users\user\Tools\ghidra-scripts' -postScript DecompileAt.java "$o" "$@" ;;
esac
