#!/usr/bin/env bash
# The Linux files installed, updated to and removed for real, on a machine that is thrown away
# afterwards (a CI runner): it installs packages as root.
#
#   rehearse.sh deb <ours.deb> <version> <released.deb>             the update, back to 5.x, and removal
#   rehearse.sh appimage <ours.AppImage> <released.AppImage>        starting it, and 5.x updating to it
#   rehearse.sh rpm <image> <ours.rpm> <version> <released.rpm>     the update and removal, in a container
#
# The released files are a 5.x release's. Updates are made with the commands electron-updater in 5.x
# runs (DebUpdater, RpmUpdater, AppImageUpdater). deb and appimage need xvfb, a software Vulkan
# (mesa-vulkan-drivers), xdg-utils and desktop-file-utils; appimage needs fuse3 for its ordinary start,
# and not FUSE 2; rpm needs docker.
set -euo pipefail
[ -n "${CI:-}" ] || { echo "This installs and removes the real app. It runs only on a throwaway CI machine (CI is not set)." >&2; exit 1; }

folder='/opt/Dota 2 Mod Manager'
program="$folder/dota2-mod-manager"
link=/usr/bin/dota2-mod-manager
entry=/usr/share/applications/dota2-mod-manager.desktop
package=dota-2-mod-manager

fail() { echo "::error::$*"; exit 1; }
check() { # check <what> <command...>
  local what=$1; shift
  "$@" || fail "$what"
  echo "  ok  $what"
}
gone() { [ ! -e "$1" ] && [ ! -L "$1" ]; }

# what must be there after ours is installed, however it was; $1 is deb or rpm
installed() {
  local want have
  check 'the program can be run' test -x "$program"
  want=$(printf '%s\n' LICENSE NOTICE THIRD-PARTY-LICENSES.txt dota2-mod-manager resources/package-type)
  have=$(cd "$folder" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
  check "nothing of Electron is left in $folder (found: $(echo $have))" test "$have" = "$want"
  check 'no empty folder of it either' test -z "$(find "$folder" -type d -empty)"
  check "it knows it came as a .$1" test "$(cat "$folder/resources/package-type")" = "$1"
  check "$link opens it" test "$(readlink "$link")" = "$program"
  for old in /etc/alternatives /var/lib/dpkg/alternatives /var/lib/alternatives /var/lib/rpm/alternatives /etc/apparmor.d; do
    check "no $old/dota2-mod-manager" gone "$old/dota2-mod-manager"
  done
  check 'the menu entry opens links' grep -q 'x-scheme-handler/d2mm' "$entry"
  check 'and the system has read it' grep -q '^x-scheme-handler/d2mm=.*dota2-mod-manager\.desktop' /usr/share/applications/mimeinfo.cache
  check '.d2mm has its type' grep -q '^application/x-d2mm:\*\.d2mm' /usr/share/mime/globs
  check 'an icon' test -s /usr/share/icons/hicolor/256x256/apps/dota2-mod-manager.png
  if ldd "$program" | grep 'not found'; then fail 'the package did not bring a library the program names'; fi
  for lib in libvulkan.so.1 libwayland-client.so.0; do
    check "$lib is on the system" sh -c "PATH=\$PATH:/sbin:/usr/sbin ldconfig -p | grep -q '$lib '"
  done
}

removed() {
  for left in "$folder" "$link" "$entry" /usr/share/mime/packages/dota2-mod-manager.xml /usr/share/icons/hicolor/256x256/apps/dota2-mod-manager.png; do
    check "no $left" gone "$left"
  done
  if grep -q dota2-mod-manager /usr/share/applications/mimeinfo.cache 2>/dev/null; then fail 'the system still opens d2mm:// with it'; fi
}

# a screen, and a home and data folder nothing else has touched
screen() {
  work=$(mktemp -d)
  export HOME="$work/home" MM_GPUI_USER_DATA="$work/data" DISPLAY=:93
  mkdir -p "$HOME" "$MM_GPUI_USER_DATA"
  Xvfb "$DISPLAY" -screen 0 1500x950x24 > "$work/xvfb.log" 2>&1 &
  xvfb=$!
  trap 'kill "$xvfb" 2>/dev/null || true' EXIT
  sleep 2
  check 'a screen' kill -0 "$xvfb"
}

# our processes in the group of $1; the kernel keeps 15 letters of a name
running() { pgrep -g "$1" -x dota2-mod-manag > /dev/null; }

# starts <what> <command...>: it is there after 10 seconds
starts() {
  local what=$1 pid; shift
  # a group of its own: an AppImage's runtime may stay as the parent of the program
  setsid "$@" "--write-jail=$MM_GPUI_USER_DATA" > "$work/app.log" 2>&1 &
  pid=$!
  sleep 10
  if ! running "$pid"; then cat "$work/app.log"; fail "$what: it is not running after 10 seconds"; fi
  echo "  ok  $what: running after 10 seconds"
  kill -- "-$pid" 2>/dev/null || true
  sleep 2
  kill -9 -- "-$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
}

# DebUpdater: dpkg, and apt for what dpkg found missing
update_deb() { sudo dpkg -i "$1" || sudo apt-get install -f -y; }

rehearse_deb() {
  local ours version released
  ours=$(realpath "$1"); version=$2; released=$(realpath "$3")
  screen
  dpkg-deb --info "$ours"
  sudo apt-get install -y "$released"
  check '5.x is installed' test -e "$folder/resources/app.asar"

  echo "> the update"
  update_deb "$ours"
  check "version $version" test "$(dpkg-query -W -f '${Version} ${Status}' $package)" = "${version//-/\~} install ok installed"
  installed deb
  check 'dpkg finds every file as it was packed' test -z "$(dpkg --verify $package)"
  check 'xdg-mime names it for d2mm links' test "$(xdg-mime query default x-scheme-handler/d2mm)" = dota2-mod-manager.desktop
  check 'and for .d2mm files' test "$(xdg-mime query default application/x-d2mm)" = dota2-mod-manager.desktop
  starts 'the installed program' "$program"
  starts 'the command' dota2-mod-manager

  echo "> back to 5.x, and here again"
  sudo apt-get install -y --allow-downgrades "$released"
  check '5.x is back, with its command' test "$(readlink -f "$link")" = "$program" -a -e "$folder/resources/app.asar"
  update_deb "$ours"
  installed deb

  echo "> ours over ours, and removal"
  update_deb "$ours"
  installed deb
  sudo dpkg --remove $package
  removed
  sudo dpkg --purge $package
}

rehearse_appimage() {
  local ours released app before pid
  ours=$(realpath "$1"); released=$(realpath "$2")
  screen
  # as somebody keeps it: a name of their own, in a folder with a space
  app="$work/my apps/mods.AppImage"
  mkdir -p "$(dirname "$app")"
  cp "$ours" "$app"
  chmod +x "$app"
  starts 'the AppImage' "$app"
  starts 'the AppImage without FUSE' "$app" --appimage-extract-and-run

  echo "> what it carries"
  (cd "$work" && "$app" --appimage-extract > /dev/null)
  find "$work/squashfs-root/usr/lib" -type f
  check 'AppRun starts out of the unpacked folder' test -x "$work/squashfs-root/AppRun"
  starts 'the unpacked AppImage' "$work/squashfs-root/AppRun"

  # AppImageUpdater: the file at $APPIMAGE is unlinked, the new one moved to its place and started,
  # with the environment the old AppImage's AppRun made
  update() {
    cp "$released" "$app"; chmod +x "$app"
    before=$(stat -c %i "$app")
    cp "$ours" "$work/update.AppImage"; chmod 755 "$work/update.AppImage"
    rm "$app"
    mv -f "$work/update.AppImage" "$app"
    check 'another file is at the same path' test "$(stat -c %i "$app")" != "$before"
  }
  local old=/tmp/.mount_modsOld
  local env=(env "APPIMAGE=$app" "APPDIR=$old" "OWD=$work" "PATH=$old:$old/usr/sbin:$PATH" "LD_LIBRARY_PATH=$old/usr/lib"
    "XDG_DATA_DIRS=$old/usr/share/:/usr/share/gnome:/usr/local/share/:/usr/share/" "GSETTINGS_SCHEMA_DIR=$old/usr/share/glib-2.0/schemas" APPIMAGE_SILENT_INSTALL=true)
  echo '> "Restart and update" in 5.x'
  update
  starts 'the updated AppImage' "${env[@]}" "$app"

  echo '> an update made as 5.x quits, which waits for the new file to end'
  update
  check 'it ends by itself, with no window' timeout 30 "${env[@]}" APPIMAGE_EXIT_AFTER_INSTALL=true "$app"
  pid=$(pgrep -x dota2-mod-manag || true)
  check 'and leaves nothing running' test -z "$pid"
}

rehearse_rpm() {
  local image=$1 here work
  here=$(dirname "$(realpath "$0")")
  work=$(mktemp -d)
  cp "$here/rehearse.sh" "$work/"
  cp "$2" "$work/ours.rpm"
  cp "$4" "$work/released.rpm"
  chmod -R a+rX "$work"
  docker run --rm -e CI=true -v "$work:/rehearsal:ro" "$image" bash /rehearsal/rehearse.sh rpm-inside "$3"
}

# RpmUpdater's commands, by the first of these the system has
install_rpm() {
  if command -v zypper > /dev/null; then zypper --non-interactive --no-refresh install --allow-unsigned-rpm -f "$1"
  else dnf install --nogpgcheck -y "$1"; fi
}

# As root in a container of the distribution. Nothing is started: what is asked here is whether the
# distribution has everything the package requires, and whether 5.x's scripts leave ours alone.
rehearse_rpm_inside() {
  local version=$1
  # what a desktop has and a bare container may not: the programs that list what opens a link or a file
  if command -v zypper > /dev/null; then
    zypper --non-interactive refresh
    zypper --non-interactive install desktop-file-utils shared-mime-info
  else
    dnf install -y desktop-file-utils shared-mime-info
  fi
  install_rpm /rehearsal/released.rpm
  check '5.x is installed' test -e "$folder/resources/app.asar"
  install_rpm /rehearsal/ours.rpm
  check "version $version, and only it" test "$(rpm -q --qf '%{VERSION}\n' $package)" = "${version//-/\~}"
  installed rpm
  check 'rpm finds every file as it was packed' rpm -V --nodeps $package
  install_rpm /rehearsal/ours.rpm
  rpm -e $package
  removed
}

mode=${1:-}
[ $# -gt 0 ] && shift
case "$mode/$#" in
  deb/3) rehearse_deb "$@" ;;
  appimage/2) rehearse_appimage "$@" ;;
  rpm/4) rehearse_rpm "$@" ;;
  rpm-inside/1) rehearse_rpm_inside "$@" ;;
  *) sed -n '2,/^set /p' "$0" | sed -e '/^set /d' -e 's/^# \{0,1\}//' >&2; exit 2 ;;
esac
echo
echo "All checks passed."
