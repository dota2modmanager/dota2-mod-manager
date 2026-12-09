cd /c/Users/user/Desktop/dota2-mod-manager
while true; do i=$(powershell -NoProfile -File tools/mods/dota-bench/idle.ps1 2>/dev/null | tr -d '\r'); [ "${i:-0}" -ge 150 ] && break; sleep 30; done
echo "idle $i at $(date +%T)"
export MM_TP=1 MM_SPOTS='{"rune_dire":[-996,4580],"river_bot":[3500,-3500],"mid":[0,0],"dire_base":[7020,6146]}'
npm run dota:bench -- --map full --camera 1134 --out "${OUT:-gref15}" 2>&1 | tail -15
