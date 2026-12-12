# Как мы разбирали Dota 2: 3D-карта, 3D-превью героев, client.dll, консоль и бенч

Это сводка всего, что понадобилось, чтобы сделать в приложении 3D-карту и 3D-превью героев,
сверить их с игрой до пикселя и гонять мод в настоящей игре машиной. Цель простая: чтобы любой
мог повторить работу с нуля, не спрашивая у тех, кто её делал.

Адреса в `client.dll` и прочих DLL живут до следующего патча Доты. Даты рядом с адресами
говорят, на какой сборке их читали. После обновления адрес ищется заново по строке (раздел
«client.dll»), а не берётся отсюда.

## Где что лежит

| Что | Где |
|---|---|
| 3D-карта, сторона окна (three.js): камера, свет, вода, земля, деревья, ветер, погода, AO | `renderer/catalog/decor/map-*.ts` |
| 3D-карта, сторона Rust: сборка сцены из файлов игры | `crates/mm-core/src/looks/map_*.rs` |
| 3D-превью героя (окно): сцена, камера, шейдер героя, частицы, пьедестал, фон | `renderer/catalog/preview3d/` |
| 3D-превью героя (Rust): модель, лоадаут, частицы, масштаб, бодигруппы | `crates/mm-core/src/models/` |
| Бенч: мод в настоящей игре, машиной | `tools/mods/dota-bench.mjs`, `tools/mods/dota-bench/` |
| Набор для реверса (скрипты как их запускали) | `tools/re/` |
| Как делать моды руками и с ИИ, инструменты (VRF, Blender, компилятор) | `skills/dota2-modding/` |
| Снимок окна и вопрос к DOM без рук (`MM_SHOT`, `MM_EVAL`) | `src-tauri/src/harness.rs` |

Самые полезные комментарии в коде, их стоит прочесть первыми:

- `renderer/catalog/decor/map-camera.ts`: камера игры (`CDOTA_Camera`) целиком, с формулами
  дистанции, FOV, тумана и дальней плоскости от зума.
- `renderer/catalog/decor/map-light.ts` и `map-zones.ts`: как игра смешивает четыре зоны света
  карты по месту камеры, смена дня и ночи, лампы и жаровни.
- `renderer/catalog/preview3d/hero-material.ts`: шейдер героя `hero.vfx` (маски, fresnel warp,
  diffuse warp, металл).
- Шапка `tools/mods/dota-bench.mjs`: всё, что бенч умеет, и почему так.

## Инструменты

| Инструмент | Для чего | Откуда |
|---|---|---|
| Source2Viewer-CLI (ValveResourceFormat, VRF) | вытащить и декомпилировать файлы из VPK, модели в glb, блоки скомпилированных файлов, метаданные шейдеров `.vcs` | https://github.com/ValveResourceFormat/ValveResourceFormat/releases |
| RenderDoc | захват кадра игры: каждый draw, его шейдеры, константы, текстуры, глубина | https://renderdoc.org |
| Ghidra 12.2 + JDK 25 | декомпиляция функций `client.dll` в C | https://ghidra-sre.org, https://adoptium.net |
| REA (`rea-agents`, npm) | конвейер исследования бинарника поверх Ghidra, отчёты-«улики» | npm `rea-agents` |
| Python 3.12 + `capstone`, `pefile`, `zstandard` | быстрые зонды по DLL без Ghidra (`tools/re/*.py`) | pip |
| Panorama Debugger | дерево панелей UI игры, стили, JS-консоль Panorama | встроен в игру, `-dev`, F6 |
| Консоль игры + `console.log` | команды в игру, ответы из лога | `-console -condebug` |
| Blender 4.2+ | рендер модов без игры, glb из VRF | https://blender.org |
| Workshop Tools (`resourcecompiler.exe`) | компиляция исходников в формат игры | DLC Dota 2 Workshop Tools в Steam |

У Fleece всё это стоит в `C:\Users\user\Tools\` (`ghidra_12.2_PUBLIC`, `jdk-25.0.5.1+2`,
`node-v24.22.3-win-x64`, `RenderDoc`, `vrf`, `rea`, `re`). Скрипты в `tools/re/` местами помнят эти
пути: поменяй их на свои.

## Флаги запуска игры

| Флаг | Что делает | Зачем нам |
|---|---|---|
| `-console` | консоль доступна с клавиши | команды в игру |
| `-condebug` | всё из консоли пишется в `game/dota/console.log` | единственный обратный канал: бенч и зонды читают ответы оттуда |
| `-dev` | режим разработчика: F6 открывает Panorama Debugger | дерево UI, JS-консоль, дампы Panorama. Под `-dev` неизвестная команда больше не пишется в лог как Unknown command, поэтому метка партии команд там делается через `echo` |
| `-insecure` | игра не ходит на серверы с VAC | нужно для RenderDoc (инъекция в процесс) и для запуска `dota2.exe` мимо Steam. Только демо и локальные карты: лобби и матчи на серверах Valve с ним не работают |
| `-novid` | без заставки | быстрее старт |
| `-windowed -noborder -w 1920 -h 1080` | окно ровно 1920x1080 | все координаты кликов бенча посчитаны под это окно |
| `-dx11` | рендер на D3D11 | RenderDoc-скрипты в `tools/re/rd_*.py` написаны под D3D11 |
| `-language <язык>` | папка языка | моды монтируются через папку языка (см. `crates/mm-core/src/game/gamelang.rs`) |
| `+con_enable 1`, `+bind <клавиша> toggleconsole` | консоль на известной клавише | при свежем профиле (`USRLOCALDOTA`) клавиши по умолчанию |
| `+dota_demo_hero npc_dota_hero_<имя>` | сразу в Hero Demo с этим героем, без меню | основа бенча |
| `+dota_hero_demo_map <small\|full>` | маленькая карта демо или вся карта | `full` для снимков 3D-карты |
| `+dota_camera_distance <n>` | дистанция камеры (в игре 1134) | крупнее герой на снимках |

`steam.exe -applaunch 570 <аргументы>` иногда теряет аргументы (Steam ответил
`ShowLaunchOption "0"`, игра открылась в меню только с опциями игрока, 2026-12-03). Тогда бенч с
`--direct` запускает `game/bin/win64/dota2.exe` сам, с `-insecure`.

Переменная окружения `USRLOCALDOTA=<папка>` даёт игре отдельную папку настроек (`cfg/video.txt`,
бинды). Так бенч графики (`tools/re/vbench/`) гоняет игру с нужным профилем видео, не трогая
настройки игрока.

## Консоль: как слать команды и читать ответы

Сетевые консоли (`-netconport`, VConsole) в ритейл-клиенте не отвечают. Поэтому всё идёт через
окно:

1. `tools/mods/dota-bench/console.ps1` выводит окно Доты вперёд (Alt-тап, иначе Windows не
   отдаст фокус), жмёт клавишу консоли сканкодом, печатает команды как Unicode-символы с Enter и
   закрывает консоль. Клавиша консоли берётся из биндов игрока (`dotakeys_personal.lst`).
2. Первой в партии идёт метка: команда, которой нет. Её «Unknown command» в `console.log`
   доказывает, что консоль приняла партию, а не открылся чат. Под `-dev` вместо неё `echo <метка>`.
3. Ответы читаются из `console.log` с того места, где он был до партии.
4. Канал Console по умолчанию ConsoleOnly: значения переменных, `find`, `help` в лог не попадают.
   `log_flags Console -ConsoleOnly` снимает это. Что всё равно не попадает, фотографируется с
   открытой консолью (`probe.mjs look`).

`tools/re/probe.mjs` делает это одной строкой из терминала:

```
node tools/re/probe.mjs start                 # Дота в окне с -dev -condebug -console, ждёт меню
node tools/re/probe.mjs cmd "find camera"     # команды, ответ из console.log
node tools/re/probe.mjs look "help dota_dev" shot.png
node tools/re/probe.mjs key f6                # Panorama Debugger
node tools/re/probe.mjs click 470 30          # клик в окне (ещё rclick, hover, drag)
node tools/re/probe.mjs shot out.png
node tools/re/probe.mjs quit
```

## Команды, которые мы нашли и используем

Читы чата (`-lvlup`, `-item`, `-wtf`) в консоли называются иначе: таблица соответствий лежит в
`client.dll`. Одна партия в консоль быстрее, чем печатать каждый чит в чат, а `say` из консоли
доходит до сервера просто текстом и ничего не делает.

| Команда | Что делает |
|---|---|
| `sv_cheats 1` | читы (демо и лобби с читами) |
| `dota_hero_maxlevel` | чат `-lvlmax` |
| `dota_create_item item_ultimate_scepter` / `item_aghanims_shard` | чат `-item`, предмет выбранному юниту (сначала F1) |
| `dota_ability_debug_enable` | чат `-wtf`, без кулдаунов и маны |
| `dota_select_hero npc_dota_hero_<имя>` | пик героя в лобби |
| `dota_dev forcegamestart` | начать матч сразу |
| `dota_dev hero_teleport` | герой туда, где курсор |
| `dota_kill_unit_by_name npc_dota_hero_<имя>` | убить героя (снять смерть и респаун) |
| `dota_camera_set_lookatpos <x> <y>` | камера на точку карты в мировых координатах |
| `dota_camera_lock 1` / `0` | держать камеру на герое |
| `dota_camera_distance <n>` | дистанция камеры |
| `dota_all_vision 1` | без тумана войны |
| `dota_daynightcycle_pause 1` | остановить смену дня и ночи |
| `dota_pause` | пауза |
| `host_timescale 0.25` / `1` | замедление (смерть в slow motion) |
| `fps_max <n>` | потолок FPS (`999` для замера, `60` для загрузки видеокарты) |
| `cl_showfps 2`, `cl_resetfps`, `cl_printfps` | замер FPS; `cl_printfps` пишет среднее за 1000 кадров в лог (так же делает `cfg/perftest.cfg` игры) |
| `log_flags Console -ConsoleOnly` | ответы консоли в `console.log` |
| `panorama_dispatch_event "DOTAShowItemDefPage(<id>)"` | открыть страницу предмета с 3D-превью героя в нём, без владения предметом |
| `disconnect`, `quit` | выйти из матча, закрыть игру |
| `cl_panorama_typescript_declarations` | дамп API Panorama в виде TypeScript-объявлений |
| `dump_panorama_css_properties` | дамп всех CSS-свойств Panorama |
| `dump_panorama_events` | дамп всех событий Panorama (то, что принимает `panorama_dispatch_event`) |

Переменные графики, которые бенч графики переключает по одной (`tools/re/vbench/settings.mjs`):
`dota_cheap_water`, `cl_globallight_shadow_mode`, `r_ssao`, `r_deferred_specular`,
`r_deferred_specular_bloom`, `r_deferred_additive_pass`, `r_deferred_simple_light` (лампы
горят только при обоих последних), `r_deferred_height_fog`, `r_dota_normal_maps`,
`r_dota_allow_parallax_mapping`, `r_dota_allow_wind_on_trees`, `r_grass_quality`,
`dota_ambient_creatures`, `dota_ambient_cloth`, `r_dota_fxaa`, `r_texture_stream_mip_bias`.

Переменные камеры, по которым написана камера 3D-карты: `dota_camera_pitch_max`,
`dota_camera_distance_min`, `dota_camera_distance`, `dota_camera_distance_teamspec`,
`dota_camera_fov_min`, `dota_camera_fov_max`, `dota_camera_fov_min_teamspec`,
`dota_camera_fog_*_zoomed_in` / `_out`, `dota_camera_zfar_zoomed_in` / `_out`,
`dota_camera_disable_yaw`, `dota_camera_speed`, `dota_camera_mousewheel_frametime_multiplier`.
Время суток: `dota_tod_transition_speed`, `dota_tod_slow_transition_speed`.

Свои команды ищутся так: `probe.mjs cmd "find <слово>"` (с `log_flags`), а то, что в `find` не
видно, ищется строкой в `client.dll` (`xref.py`).

## Panorama Debugger

Запуск игры с `-dev`, в игре F6. Открывается отдельное окно «Panorama Debugger»:

- слева дерево всех панелей UI, клик по панели подсвечивает её в игре;
- справа её стили, классы, атрибуты, вычисленные размеры;
- внизу поле «JavaScript Console»: JS выполняется в контексте выбранной панели (клик по строке
  дерева задаёт контекст). Отсюда видно `$`, `GameUI`, `Game`, `Players`, `Entities` и прочий API
  Panorama, их полный список дают дампы выше.

Автоматизация: `tools/re/jsrun.ps1 -Js "<код>" [-Pick x,y] [-Out shot.png]` находит окно отладчика
по заголовку, кликает в поле и печатает код. Известное ограничение на 2026-12: Enter, посланный
автоматикой, код пока не выполняет (перебраны `vk`, `numpad`, `ctrl`, `post`, `sendmsg`, `long`,
`cr`, `lf`, ключ `-Submit`). Вручную Enter работает. `tools/re/dbgclose.ps1` закрывает отладчик
через WM_CLOSE, чтобы главным окном процесса снова стала игра (иначе скрипты бенча ищут не то окно).

Для кликов по UI Доты: Panorama принимает клик только по панели, над которой курсор уже стоит,
поэтому перед кликом курсор сначала наводится рядом и потом на точку (`hover`, затем `click`).

## Бенч

`npm run dota:bench -- --vpk mod.vpk --hero <герой>`. Что он делает, все ключи и как читать
результат, расписано в `skills/dota2-modding/references/testing.md` и в шапке
`tools/mods/dota-bench.mjs`. Кратко: ставит мод через установщик приложения, запускает Hero Demo с
героем, уровень 30, Аганим и Шард, осмотр героя, манекен и враг, атака, все способности,
пробежка, потом закрывает игру, копирует `console.log` и снимает мод. Результат: картинки,
`verdict.json` (машинный вердикт, качается ли атака), `console.log` (ошибки путей, звуков,
материалов и «Attempting to use invalid particle definition», единственный след эффекта, который
игра отвергла).

Режимы: `--lobby` (матч на серверах Valve, некоторые вещи ломаются только там), `--loadout`
(герой на пьедестале в меню героев), `--fps` (FPS реальной карты в приватном лобби),
`--direct` (мимо Steam), `--towers`, `--sound` (запись звука и поиск своего семпла).

### Можно ли гонять бенч в фоне, не занимая мышь

Честно: на сегодня нет. Бенч занимает экран, клавиатуру и мышь на время прогона (около трёх
минут). Причины:

- Ввод в Доту идёт через `SendInput` (сканкоды) и `SetCursorPos`. Игра читает клавиши и мышь
  только у окна в фокусе, поэтому каждое действие сначала выводит Доту вперёд и проверяет, что она
  впереди.
- Сетевые консоли (`-netconport`, VConsole) в ритейле не отвечают, так что даже консоль, а не
  только клики, идёт через окно.

Что уже сделано, чтобы занимать меньше:

- Всё, что можно, переведено с кликов на консоль: читы чата стали консольными командами, пик и
  старт матча через `dota_select_hero` и `dota_dev forcegamestart`, камера через
  `dota_camera_set_lookatpos`. Кликами остаются кнопки лобби, демо-панель и осмотр героя.
- Снимки карты по точкам (`MM_SPOTS`) и прогон настроек графики (`MM_STEPS`) идут только через
  консоль, без мыши. Клавиатура и фокус всё равно нужны на время ввода консоли.
- Бенч не стартует, если кто-то трогал компьютер последние две минуты, и ждёт простоя
  (`tools/re/bench/bench15.sh` ждёт 150 секунд без ввода и сам запускается).

Что не пробовали и что могло бы освободить мышь: отдельная сессия Windows (второй пользователь
через RDP на тот же компьютер, у неё свой ввод и свой рабочий стол) или виртуальная машина с
пробросом видеокарты. Обычная виртуалка без GPU Доту нормально не потянет. Если кто-то это
проверит, допишите сюда.

## RenderDoc: кадр игры по косточкам

Запуск игры под RenderDoc (VAC выключен, поэтому `-insecure`):

```
renderdoccmd.exe capture -d "<game>/bin/win64" -c captures/dota_frame "<game>/bin/win64/dota2.exe" ^
  -insecure -dx11 +con_enable 1 +bind ` toggleconsole -novid -condebug -dev -language russian ^
  -windowed -noborder -w 1920 -h 1080 +dota_hero_demo_map full +dota_demo_hero npc_dota_hero_axe
```

Бенч делает это сам: `MM_RD=<шаблон пути захвата>` запускает игру под RenderDoc и жмёт F12 в каждой
точке `MM_SPOTS` (F12 посылается виртуальной клавишей, RenderDoc читает её через
`GetAsyncKeyState`). Захват весит 100-150 МБ.

Разбор захвата без окна: `tools/re/rd_*.py` запускаются внутри RenderDoc,
`RD_IN=<.rdc> RD_OUT=<куда> RD_EID=<номер события> qrenderdoc.exe --python tools/re/rd_<скрипт>.py`.
Главные:

| Скрипт | Даёт |
|---|---|
| `rd_dump.py` | все draw кадра с шейдерами в `draws.json` и тексты шейдеров |
| `rd_acts.py` | список событий в диапазоне |
| `rd_ps.py`, `rd_vs.py`, `rd_sh.py` | дизассемблер шейдера на событии |
| `rd_cbvars.py` | все константы буферов (имена из RDEF вершинного шейдера) |
| `rd_srv.py`, `rd_bound.py`, `rd_tex.py`, `rd_texnames.py` | текстуры на событии, их байты |
| `rd_pix.py`, `rd_hist.py`, `rd_dbg.py` | значение пикселя, история пикселя, отладка шейдера на пикселе |
| `rd_postvs.py`, `rd_vin.py`, `rd_vall.py`, `rd_inst.py` | вершины до и после VS, инстансы |
| `rd_state.py`, `rd_depth.py`, `rd_rtfmt.py` | blend, depth, форматы целей |
| `rd_match.py` | какой файл `.vcs` и какой его вариант выполнил каждый draw |
| `rd_bundle.py` | захват на `-vulkan`: всё, что нужно, чтобы повторить выбранные draw своим рендером (`crates/mm-render/README.md`) |

Так считаны камера (FOV 70 рисует 66 градусов по вертикали), свет зон карты «до цифры», туман,
тонмап, SSAO. Эталонные кадры для сверки 3D-карты: `tools/re/bench/mkref*.py` делает их из захватов,
`err2.py` считает среднюю ошибку RGB по четырём точкам (`base4w.json`).

## client.dll: Ghidra, быстрые зонды, REA

`client.dll` лежит в `game/dota/bin/win64/`. Сама DLL и декомпилированный из неё код в репозиторий
не кладутся: это код Valve. Кладутся инструменты и то, что мы из него поняли (комментарии в коде
со ссылкой на адрес и дату).

**Быстрый путь, секунды.** Без Ghidra, на Python с capstone и pefile:

```
python -I tools/re/xref.py client.dll "dota_camera_fov_max"   # строка -> код, который её берёт -> функция (.pdata) -> дизассемблер, ~40 с
python -I tools/re/callers.py client.dll 0x181e3aae0           # кто вызывает функцию
python -I tools/re/consts.py client.dll 0x181e3aae0            # float-константы, которые функция читает
python -I tools/re/leastr.py client.dll 0x181e3aae0            # C-строки рядом с кодом
python -I tools/re/vtable.py client.dll CDOTA_Camera           # vtable класса по RTTI
python -I tools/re/fieldscan.py client.dll <от> <до> 0x48,0x50 # функции, читающие эти смещения структуры
python -I tools/re/addrref.py client.dll <адрес>               # кто берёт адрес
python -I tools/re/disasm.py client.dll <адрес> [сколько]
```

Обычный путь поиска: имя консольной переменной или строка лога -> `xref.py` -> функция -> её
вызывающие и константы -> декомпиляция одной этой функции.

**Ghidra, только нужные функции, ~10 с.** Полный анализ `client.dll` идёт часами, поэтому импорт
без анализа и декомпиляция по адресам (`tools/re/ghidra/DecompileAt.java`):

```
bash tools/re/ghidra/ghidra-quick.sh import <путь>/client.dll client     # один раз и после каждого патча
bash tools/re/ghidra/ghidra-quick.sh decompile client client.dll out.c 0x181e3aae0 0x1817ec240
```

Скрипт выставляет `JAVA_HOME` на JDK 25, свою домашнюю папку Ghidra и 6 ГБ памяти; пути внутри
поправь под себя.

**REA.** `rea-agents` (npm) прогоняет «составное расследование» бинарника поверх headless Ghidra и
пишет отчёт с хешем файла, профилем анализа и находками. Нужны Node 24.22+, JDK 25 и Ghidra 12.2;
`tools/re/rea.sh` запускает его со своими версиями (системная Node 24.17 для него стара). Так
разбирали `materialsystem2.dll`.

**Что уже найдено (сборка конца ноября 2026, адреса сдвинутся):**

| Адрес | Что | Где использовано |
|---|---|---|
| `CDOTA_Camera` | камера: питч 60, зум 0..1, дистанция, FOV, туман и zfar от зума | `map-camera.ts` (2026-11-28) |
| `0x181e3aae0` | выбор и смешивание зон света карты по месту камеры | `map-zones.ts` (2026-11-26) |
| `0x1817ec240`, `0x18180bff0` | упаковка ламп для `deferred_local_light_cs` из ключей сущности | `map-light.ts` |
| менеджер света | день и ночь по пять минут, скорость перехода | `map-light.ts` (2026-11-25) |
| `0x181d819d1` | `LoadoutScale`, иначе `ModelScale` для героя в лоадауте | `crates/mm-core/src/models/hero_preview_picks.rs` |
| `V_StringToVector` | направление света витрины героя читается как вектор, не углы | `crates/mm-core/src/models/hero_showcase.rs` |
| таблица читов чата | `-lvlmax` = `dota_hero_maxlevel`, `-wtf` = `dota_ability_debug_enable` | `dota-bench.mjs` |

## Шейдеры игры (.vcs)

Шейдеры лежат в `game/dota/shaders_pc_dir.vpk`. Байткод кадров сжат zstd со словарём, который
VRF держит у себя внутри.

```
Source2Viewer-CLI.exe -i shaders_pc_dir.vpk -f shaders/vfx/hero_pc_50_ -o sh
Source2Viewer-CLI.exe -i sh/shaders/vfx/hero_pc_50_ps.vcs -b DATA > hero_ps_data.txt     # метаданные, ~3 с
python -I tools/re/vcsmap.py hero_ps_data.txt hero_ps_map.json                          # комбо, переменные, кадры
python -I tools/re/annot.py hero_ps_map.json sh/.../hero_pc_50_ps.vcs dict.bin out.asm S_MODE_FORWARD=1 ...
```

`annot.py` выдаёт один статический комбо как ассемблер ps_5_0 с именами констант материала и
текстур (CB0 = буфер материала). `dict.bin` это словарь zstd, вырезанный из
`Source2Viewer-CLI.exe` (64 КБ по смещению 13614052 в той версии VRF, что стояла; в другой версии
смещение будет другим). Вершинные шейдеры сохраняют RDEF: имена `$Globals`,
`PerViewConstantBuffer_t`, `DotaGlobalParams_t` со смещениями. `dx.py` дизассемблирует все
уникальные варианты `.vcs` (пиксельный шейдер героя: 53 681 вариант за 142 с).

Маски `hero.vfx`: masks1 R detail, G warp (строка warp), B metalness, A self-illum (всегда
подмешивается к альбедо); masks2 R сила блика, G rim, B тонировать блик цветом, A экспонента
блика.

## Сверка 3D с игрой

- **Карта.** `tools/re/mapshot.mjs`, `mapshot-multi.mjs`: наша 3D-карта (отладочная сборка
  приложения, окно «Своя карта») снимается в тех же точках, что игра. Точки игры снимает бенч с
  `MM_SPOTS='{"mid":[0,0],...}'`, эталоны из RenderDoc. `tools/re/bench/README.txt` описывает
  стенд.
- **Каждая настройка графики.** `tools/re/vbench/game.mjs` гоняет игру с профилем и переключает
  настройки по одной, `ours.mjs` делает то же с нашей картой, `compare.py` сравнивает, что меняет
  настройка в игре и у нас.
- **Скорость карты.** `tools/re/mapperf.mjs` пишет времена кадров окна карты при движении камеры
  (и CPU-профиль).
- **Герои.** `refshot.sh` снимает лоадаут героя в игре, `ourshot.mjs` наше превью того же героя,
  `cmp.py` сравнивает. Предметы: `itemshot.sh` (страница предмета в игре через
  `panorama_dispatch_event`), `itemours.mjs` (наша примерка), `ba.py` и `pair.py` склеивают в лист.
- **Зонды в окне приложения.** `*-dump.js` в `tools/re/` это выражения для `MM_EVAL`: сцена
  превью (`globalThis.__mmViewer`), карта (`globalThis.__mmMap`), кости, эффекты, плоскости.
  `viewer-probes.patch` добавляет эти глобальные ссылки в отладочную сборку.

## Чего здесь нет и почему

- `client.dll`, `.vcs`, декомпилированный C и дизассемблер шейдеров Valve: это код Valve, его
  делает из своей копии игры каждый сам командами выше.
- Захваты RenderDoc (100-150 МБ каждый) и эталонные картинки: слишком тяжёлые для git, снимаются
  заново бенчем.
- Личные конфиги и Steam ID.

## Безопасность аккаунта

`-insecure`, RenderDoc и `-dev` только для демо и локальных карт. В матчмейкинг с ними не ходить, и
моды на серверах Valve проверять только через `--lobby` в приватном лобби. Бенч сам отказывается
запускать лобби и `--fps` с `--direct` (`-insecure`).
