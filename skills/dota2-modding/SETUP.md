# Setting up (instructions for an AI assistant)

Tell the person what you did after each step, and ask before you install anything.

## 1. modkit

One program, no installer. Download the file for their system from
https://github.com/dota2modmanager/dota2-mod-manager/releases/tag/modkit-v2.0.1 :

| System | File |
|---|---|
| Windows | `modkit-windows-x64.zip` |
| Linux | `modkit-linux-x64.tar.gz` |
| macOS (Apple and Intel) | `modkit-macos-arm64.tar.gz`, `modkit-macos-x64.tar.gz` |

Windows, in PowerShell:

```powershell
$to = "$HOME\.dota2-modding"; New-Item -ItemType Directory -Force $to | Out-Null
Invoke-WebRequest https://github.com/dota2modmanager/dota2-mod-manager/releases/download/modkit-v2.0.1/modkit-windows-x64.zip -OutFile "$to\modkit.zip"
Expand-Archive -Force "$to\modkit.zip" $to; & "$to\modkit.exe" check
```

Linux, and macOS with its own file from the table in place of `modkit-linux-x64.tar.gz`:

```sh
mkdir -p ~/.dota2-modding && cd ~/.dota2-modding
curl -fL https://github.com/dota2modmanager/dota2-mod-manager/releases/download/modkit-v2.0.1/modkit-linux-x64.tar.gz | tar xz
./modkit check
```

`SHA256SUMS` in the same release has the checksums. Write the full path (`~/.dota2-modding/modkit`)
wherever the skill says `modkit`, or add the folder to PATH if the person wants that.

That version belongs to this copy of the skill. Nobody needs Rust or the source, which is the folder
`gpui/crates/modkit` of https://github.com/dota2modmanager/dota2-mod-manager.

## 2. The skill

- **Claude Code:** the person types these two lines. `--sparse` keeps the app's source out of the download:

  ```
  claude plugin marketplace add dota2modmanager/dota2-mod-manager --sparse .claude-plugin skills
  claude plugin install dota2-modding@dota2modmanager
  ```

  Someone who has version 1 types `claude plugin marketplace update dota2modmanager` and
  `claude plugin update dota2-modding@dota2modmanager`, then starts a new session.

- **Another agent that reads Agent Skills:** unpack `dota2-modding-skill.zip` from the same release into its skills folder.
- **An agent without skills:** unpack it anywhere and put this line into the AGENTS.md of the folder you work in:
  `For Dota 2 mods, read <path>/dota2-modding/SKILL.md first and follow it.`

An assistant that cannot install anything reads `SKILL.md` and follows it.

## 3. What else a mod asks for

`modkit check` lists what is there. Install what the mod in hand needs and no more.

| Tool | For | How |
|---|---|---|
| Dota 2 | everything | Steam. In an unusual place: `--game "<...>/dota 2 beta/game"` |
| Dota 2's Vulkan files | `look`, and `sheet` of models and effects | Steam > Dota 2 > Properties > DLC > "Dota 2 - Vulkan support" (free) |
| Blender, current version | models and motion of your own, another voice | https://www.blender.org/download/ (5.2 LTS is what the scripts were tested on; no add-ons) |
| Python with Pillow and numpy | pictures, effects and sounds made by a script | https://www.python.org, `python -m pip install pillow numpy` |

## 4. Tell them it is ready

Say what works now, then offer examples: "make Necrophos' spells blood red", "put Disruptor on a
tractor", "here is a picture of a mod, build it", "replace Pudge's hook sound with my recording",
"a purple river".

They install a finished mod by dragging the VPK into Dota 2 Mod Manager (https://dota2modmanager.com).
