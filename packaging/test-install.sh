#!/bin/bash
# Checks install.sh with stand-in tools: no root, no network, nothing is installed. Run: bash packaging/test-install.sh
set -u
script=$(cd "$(dirname "$0")" && pwd)/install.sh
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir "$t/assets"
for f in ubuntu-amd64.deb debian-amd64.deb fedora-x86_64.rpm tumbleweed-x86_64.rpm arch-x86_64.pkg.tar.zst 0.3.0-x86_64.flatpak; do echo "$f" >"$t/assets/desklink-$f"; done
(cd "$t/assets" && sha256sum desklink-* >SHA256SUMS)
bad=0

# try <name> <os-release lines> <tools> <uid> <expected exit> <text that must appear> [text that must not]
# A tool written name:pattern fails when its arguments match the pattern.
try() {
  local b=$t/bin tool name fail out code
  rm -rf "$b"; mkdir "$b"
  for tool in sh cat mktemp chmod rm grep head cut sha256sum; do ln -s "$(command -v $tool)" "$b/$tool"; done
  printf '#!/bin/sh\necho %s\n' "$4" >"$b/id"; printf '#!/bin/sh\necho "%s"\n' "${UNAME:-x86_64}" >"$b/uname"
  for tool in $3; do
    name=${tool%%:*}; fail=${tool#"$name"}; fail=${fail#:}
    case $name in
      curl|wget) printf '#!/bin/sh\nfor a in "$@"; do case $a in file://*) exec cat "${a#file://}";; esac; done; exit 22\n' ;;
      sudo|doas) printf '#!/bin/sh\necho "[%s] $1"\nexec "$@"\n' "$name" ;;
      *) printf '#!/bin/sh\necho "%s $*"\n[ -n "%s" ] && case "$*" in *%s*) exit 1;; esac\ncase "$*" in *install*flatpak|"add flatpak") cp_flatpak=1;; esac\n[ -n "${cp_flatpak:-}" ] && { printf "#!/bin/sh\\necho \\"flatpak \\$*\\"\\n" >%s/flatpak; chmod +x %s/flatpak; }\nexit 0\n' "$name" "$fail" "${fail:-@none@}" "$b" "$b" ;;
    esac >"$b/$name"
  done
  chmod +x "$b"/* 2>/dev/null; printf '%b\n' "$2" >"$t/os"
  out=$(env -i PATH="$b" OS_RELEASE="$t/os" OSTREE_BOOTED="${OSTREE:-/none}" XDG_CURRENT_DESKTOP="${DESK:-}" DESKLINK_BASE="${BASE-file://$t/assets}" sh <"$script" 2>&1); code=$?
  if [ "$code" = "$5" ] && [[ $out == *"$6"* ]] && { [ -z "${7:-}" ] || [[ $out != *"$7"* ]]; }; then echo "ok   $1"
  else echo "FAIL $1 (exit $code)"; echo "$out" | sed 's/^/       /'; bad=1; fi
}
said="DeskLink is installed"
ubuntu='ID=ubuntu\nVERSION_ID=24.04\nUBUNTU_CODENAME=noble'
try "Ubuntu" "$ubuntu" "curl sudo apt-get" 1000 0 "$said"
UNAME="MINGW64_NT-10.0-26100 3.6.4" try "Git Bash is told the Windows line" "" "curl" 1000 1 "irm https://desklink.derpx06.com/install.ps1 | iex" "$said"
UNAME="Linux 6.6.87-microsoft-standard-WSL2" try "Linux inside Windows too" "$ubuntu" "curl sudo apt-get" 1000 1 "in PowerShell" "$said"
UNAME="Darwin 25.1.0" try "a Mac" "" "curl" 501 1 "for the Mac yet" "$said"
try "Ubuntu without curl" "$ubuntu" "wget sudo apt-get" 1000 0 "$said"
try "one broken source does not stop it" "$ubuntu" "curl sudo apt-get:update" 1000 0 "desklink-ubuntu-amd64.deb"
try "a failed install is never called installed" "$ubuntu" "curl sudo apt-get:install" 1000 1 "DeskLink is not installed" "Open it from your apps"
try "Fedora, failed" 'ID=fedora\nVERSION_ID=43' "curl sudo dnf:install" 1000 1 "DeskLink is not installed" "Open it from your apps"
try "Debian 13" 'ID=debian\nVERSION_ID=13' "curl sudo apt-get" 1000 0 "desklink-debian-amd64.deb"
try "Debian without sudo" 'ID=debian\nVERSION_ID=13' "curl apt-get" 1000 1 "run this again as root" "$said"
try "Fedora, DeskLink is open" 'ID=fedora\nVERSION_ID=43' "curl sudo dnf pgrep" 1000 0 "DeskLink is updated"
try "Tumbleweed" 'ID=opensuse-tumbleweed\nVERSION_ID=2' "curl sudo zypper" 1000 0 "$said"
try "Arch as root" 'ID=arch' "curl pacman" 0 0 "$said"
DESK=KDE try "Arch on KDE gets its extras" 'ID=arch' "curl sudo pacman" 1000 0 "--asdeps xdg-desktop-portal-kde wl-clipboard"
DESK=GNOME try "Arch, extras failed, DeskLink is still installed" 'ID=arch' "curl sudo pacman:asdeps" 1000 0 "run: sudo pacman -Syu xdg-desktop-portal-gnome"
try "Mint 21 gets the Flatpak" 'ID=linuxmint\nID_LIKE="ubuntu debian"\nVERSION_ID=21\nUBUNTU_CODENAME=jammy' "curl sudo apt-get" 1000 0 "flatpak install --user"
try "SteamOS gets the Flatpak" 'ID=steamos\nID_LIKE=arch' "curl flatpak" 1000 0 "flatpak install --user --reinstall"
OSTREE=/dev/null try "Silverblue gets the Flatpak" 'ID=fedora\nVERSION_ID=43' "curl flatpak dnf" 1000 0 "flatpak install --user" "dnf install"
try "Alpine with doas gets Flatpak itself" 'ID=alpine\nVERSION_ID=3.23' "curl doas apk" 1000 0 "Log out and in once"
try "Flatpak cannot be had" 'ID=gentoo' "curl sudo" 1000 1 "Flatpak could not be installed" "$said"
try "no downloader" "$ubuntu" "sudo apt-get" 1000 1 "curl or wget is needed" "$said"
BASE='' try "no internet" "$ubuntu" "curl sudo apt-get" 1000 1 "could not reach GitHub" "$said"
echo tampered >>"$t/assets/desklink-ubuntu-amd64.deb"
try "a damaged download" "$ubuntu" "curl sudo apt-get" 1000 1 "nothing installed" "apt-get install"
exit $bad
