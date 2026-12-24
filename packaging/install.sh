#!/bin/sh
# Install or update DeskLink with one line, on any distribution:
#   curl -fsSL https://desklink.derpx06.com/install.sh | sh
# Downloads the package for this distribution from the newest GitHub release, checks it against the
# release's SHA256SUMS, and installs it with the system's package manager (which pulls the dependencies).
# Distributions without a package get the Flatpak (and Flatpak itself, if it is missing). DESKLINK_BASE points at another directory of assets.
set -eu

main() {
  [ "$(uname -m)" = x86_64 ] || die "only x86_64 packages are published; build from source on $(uname -m)"
  . "${OS_RELEASE:-/etc/os-release}"
  case "$ID ${ID_LIKE:-} ${VERSION_ID:-}" in
    *ubuntu*) # derivatives (Mint, Pop!_OS, Zorin, elementary) name the Ubuntu they are built on
      case ${UBUNTU_CODENAME:-} in jammy|focal|bionic) kind=flatpak ;; *) kind=ubuntu ;; esac ;;
    "debian  13"*) kind=debian ;;
    fedora\ *) kind=fedora ;;
    opensuse-tumbleweed\ *) kind=tumbleweed ;;
    arch\ *|*\ arch\ *) kind=arch ;;
    *) kind=flatpak ;;
  esac
  # A read-only system (Silverblue and other ostree images, SteamOS) takes no package of its own.
  if [ -e "${OSTREE_BOOTED:-/run/ostree-booted}" ] || [ "$ID" = steamos ]; then kind=flatpak; fi
  case $kind in
    ubuntu) file=desklink-ubuntu-amd64.deb ;;
    debian) file=desklink-debian-amd64.deb ;;
    fedora) file=desklink-fedora-x86_64.rpm ;;
    tumbleweed) file=desklink-tumbleweed-x86_64.rpm ;;
    arch) file=desklink-arch-x86_64.pkg.tar.zst ;;
    flatpak) file=desklink-x86_64.flatpak ;; # the release names it with its version
  esac
  [ "${1:-}" = --print ] && { echo "$file"; return; }

  # Root installs the Flatpak for everyone: its own --user copy would be in nobody's menu.
  if [ "$(id -u)" = 0 ]; then as_root= scope=--system
  elif has sudo; then as_root=sudo scope=--user
  elif has doas; then as_root=doas scope=--user
  else as_root=no_root scope=--user; fi
  base=${DESKLINK_BASE:-}
  if [ -z "$base" ]; then
    # Not releases/latest: that skips prereleases, and every 0.x release is one.
    tag=$(curl -fsSL https://api.github.com/repos/derpx06/DeskLink/releases |
      grep -o '"tag_name": *"v[0-9][^"]*"' | head -n 1 | cut -d'"' -f4)
    [ -n "$tag" ] || die "no release is published yet"
    base=https://github.com/derpx06/DeskLink/releases/download/$tag
  fi
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' EXIT
  chmod 755 "$dir" # apt reads the file as its own user
  curl -fsSL -o "$dir/SHA256SUMS" "$base/SHA256SUMS" || die "could not download the checksums"
  if [ "$kind" = flatpak ]; then
    file=$(grep -oE 'desklink-[0-9.]+-x86_64\.flatpak$' "$dir/SHA256SUMS" | head -n 1)
    [ -n "$file" ] || die "this release has no Flatpak"
  fi
  echo "Downloading $file"
  curl -fSL --progress-bar -o "$dir/$file" "$base/$file" || die "could not download $base/$file"
  (cd "$dir" && grep " [ *]$file\$" SHA256SUMS | sha256sum -c - >/dev/null) || die "checksum mismatch, nothing installed"

  case $kind in
    ubuntu|debian) $as_root apt-get update && $as_root apt-get install -y "$dir/$file" ;;
    fedora) $as_root dnf install -y "$dir/$file" ;;
    tumbleweed) $as_root zypper --no-gpg-checks install -y "$dir/$file" ;;
    arch) # pacman asks before installing; under `curl | sh` stdin is the script, so ask the terminal
      if (: </dev/tty) 2>/dev/null; then $as_root pacman -U --needed "$dir/$file" </dev/tty
      else $as_root pacman -U --needed --noconfirm "$dir/$file"; fi ||
        die "pacman could not install it; update the system (sudo pacman -Syu) and run this again" ;;
    flatpak)
      has flatpak || { get_flatpak; new_flatpak=1; }
      flatpak remote-add $scope --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
      flatpak install $scope --or-update -y "$dir/$file" ;;
  esac

  if [ -n "${new_flatpak:-}" ]; then echo "DeskLink is installed. Log out and in once and it is in your apps, or start it now: flatpak run derx06.desklink.com"
  elif pgrep -x desklink >/dev/null 2>&1; then echo "DeskLink is updated. Quit it and open it again to use the new version."
  else echo "DeskLink is installed. Open it from your apps."; fi
  case ${XDG_CURRENT_DESKTOP:-} in
    *GNOME*)
      if [ "$kind" != flatpak ] && ! gnome-extensions enable desklink@derx06.github.io 2>/dev/null; then
        echo "For the top-bar menu: log out, log in again, then run: gnome-extensions enable desklink@derx06.github.io"
      fi ;;
    *KDE*) [ "$kind" = flatpak ] || echo "For the panel widget: right-click the panel, Add Widgets, DeskLink." ;;
  esac
}

get_flatpak() {
  echo "Installing Flatpak first"
  if has apt-get; then $as_root apt-get update && $as_root apt-get install -y flatpak
  elif has dnf; then $as_root dnf install -y flatpak
  elif has zypper; then $as_root zypper --non-interactive install flatpak
  elif has pacman; then $as_root pacman -S --needed --noconfirm flatpak
  elif has apk; then $as_root apk add flatpak
  elif has xbps-install; then $as_root xbps-install -Sy flatpak
  elif has eopkg; then $as_root eopkg install -y flatpak
  fi
  has flatpak || die "Flatpak could not be installed. Set it up (https://flatpak.org/setup), then run this again"
}

has() { command -v "$1" >/dev/null 2>&1; }
no_root() { die "installing needs root and there is no sudo here: run this again as root"; }
die() { echo "DeskLink: $*" >&2; exit 1; }

# Last line, so a half-downloaded script runs nothing.
main "$@"
