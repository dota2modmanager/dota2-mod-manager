Стенд сверки 3D-карты с игрой (перенесён из scratchpad сессии 28.11, 02.12.2026).

captures/dota_frame*.rdc  - захваты RenderDoc игры: 2639 руна Тьмы, 6527 база Тьмы, 4580 и 8478 - мид/река.
rdref2/                   - эталон по умолчанию (video.txt аккаунта 872678949 = usr-def/cfg/video.txt).
rdlowref2/, rdssaoref/    - эталоны низких настроек и SSAO (SSAO сверять только на базе).
usr-def, usr-ssao0, usr-misha - video.txt для MM_VIDEO_TXT.
base4.json / base4w.json  - варианты камеры 4 точек (w = с разогревочным первым кадром, брать его).
err2.py                   - REF=rdref2 python err2.py <prefix>-  : средняя ошибка RGB по 4 точкам.

Снимок: MM_VIDEO_TXT=.../usr-def/cfg/video.txt WAIT=60000 STEP=6000 node ../mapshot-multi.mjs "<out>/<prefix>-" "" base4w.json
(запускать из основной копии репо, с пробами стенда из stash; err2.py читает файлы относительно текущей папки -
 запускать из папки, где лежат и снимки, и rdref2/).
RenderDoc: RD_IN=captures/... RD_OUT=... RD_EID=... qrenderdoc.exe --python ../rd_<скрипт>.py
