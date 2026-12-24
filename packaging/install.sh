#!/bin/sh
# One-line install: curl -fsSL <address of this file> | sh
# Downloads the package for this distribution from the newest GitHub release, checks it against the
# release's SHA256SUMS, and installs it with the system's package manager (which pulls the dependencies).
# Distributions without a package get the Flatpak. DESKLINK_BASE points at another directory of assets.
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

  if [ "$(id -u)" = 0 ]; then as_root=; else as_root=sudo; fi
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
      command -v flatpak >/dev/null || die "install Flatpak first (https://flatpak.org/setup), then run this again"
      flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
      flatpak install --user -y "$dir/$file" ;;
  esac

  echo "DeskLink is installed."
  case ${XDG_CURRENT_DESKTOP:-} in
    *GNOME*)
      if [ "$kind" != flatpak ] && ! gnome-extensions enable desklink@derx06.github.io 2>/dev/null; then
        echo "For the top-bar menu: log out, log in again, then run: gnome-extensions enable desklink@derx06.github.io"
      fi ;;
    *KDE*) [ "$kind" = flatpak ] || echo "For the panel widget: right-click the panel, Add Widgets, DeskLink." ;;
  esac
}

die() { echo "DeskLink: $*" >&2; exit 1; }

# Last line, so a half-downloaded script runs nothing.
main "$@"
