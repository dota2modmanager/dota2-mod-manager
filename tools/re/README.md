# tools/re

Scripts used to reverse-engineer Dota 2 for the 3D map and the 3D hero preview: probes of
`client.dll` (Python, Ghidra, REA), RenderDoc frame readers (`rd_*.py`), shader readers
(`vcsmap.py`, `annot.py`, `dx.py`), the console driver (`probe.mjs`), the Panorama Debugger driver
(`jsrun.ps1`) and the benches that hold our 3D against the game (`bench/`, `vbench/`, `mapshot*.mjs`).

They are kept as they were run, not as shipped tools: not linted, not tested, and some still
carry paths of the machine they ran on (`C:/Users/user/Tools`). The guide is
[docs/reverse-engineering.md](../../docs/reverse-engineering.md).

Nothing from Valve is here: no `client.dll`, no decompiled code, no shader disassembly, no
captures. Each of them is made again from your own copy of the game with the commands in the guide.
