#!/bin/bash
# glsl.sh [names...]: compile the map's shaders (all by default) into their .spv. The live window
# reads them again in about 2 s. GLSLANG names glslangValidator when it is not on PATH.
cd "$(dirname "$0")/../../../crates/mm-render/src/shaders"
G="${GLSLANG:-glslangValidator}"
for f in ${@:-map.vert map.frag ground.vert ground.frag water.frag shadow.vert shadow.frag}; do
  "$G" -V "$f" -o "$f.spv.tmp" | grep -v "^$f$" && echo "^ $f"; [ -s "$f.spv.tmp" ] && mv "$f.spv.tmp" "$f.spv"
done; echo compiled
