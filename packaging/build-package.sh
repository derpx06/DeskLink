#!/bin/bash
# build-package.sh <ubuntu|debian|fedora|tumbleweed|arch> <outdir>
# Builds that distribution's package from this checkout, as root inside that distribution's container
# (the release workflow and local test builds both run it). Writes the asset name install.sh expects.
set -euo pipefail
d=$1
out=$(mkdir -p "$2" && cd "$2" && pwd)
repo=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n "s/^ *version: '\([0-9.]*\)'.*/\1/p" "$repo/meson.build" | head -n 1)
work=$(mktemp -d)
src=$work/desklink-$version
mkdir "$src"
tar -C "$repo" --exclude=./.git --exclude=./target --exclude=./stage --exclude=./build -cf - . | tar -C "$src" -xf -
cd "$src"

case $d in
  ubuntu|debian)
    export DEBIAN_FRONTEND=noninteractive DEB_BUILD_OPTIONS="nocheck parallel=2"
    apt-get update -qq
    apt-get install -y -qq build-essential devscripts equivs >/dev/null
    cp -r packaging/debian debian
    apt-get build-dep -y -qq ./ >/dev/null
    dpkg-buildpackage -us -uc -b
    cp ../desklink_*.deb "$out/desklink-$d-amd64.deb" ;;

  fedora|tumbleweed)
    spec=packaging/obs/desklink.spec
    if [ "$d" = fedora ]; then
      dnf -y -q install rpm-build cargo 'dnf-command(builddep)' >/dev/null
      dnf -y -q builddep "$spec" >/dev/null
    else
      zypper -n -q in rpm-build cargo tar gzip >/dev/null
      # shellcheck disable=SC2046
      zypper -n -q in $(rpmspec -q --buildrequires "$spec" | sed 's/ *[<>=].*//') >/dev/null
    fi
    top=$work/rpm
    mkdir -p "$top/SOURCES"
    tar -C "$work" -czf "$top/SOURCES/desklink-$version.tar.gz" "desklink-$version"
    cargo vendor --locked vendor >/dev/null
    tar -czf "$top/SOURCES/vendor.tar.gz" vendor
    rpmbuild -bb --nocheck --define "_topdir $top" --define '_smp_build_ncpus 2' "$spec"
    cp "$top"/RPMS/*/desklink-[0-9]*.rpm "$out/desklink-$d-x86_64.rpm" ;;

  arch)
    pacman -Syu --noconfirm --needed base-devel rust meson gtk4 libadwaita vte4 openssl libnice gstreamer \
      gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugin-pipewire gst-libav desktop-file-utils appstream >/dev/null
    id builder >/dev/null 2>&1 || useradd -m builder
    tar -C "$work" -czf "$work/desklink-$version.tar.gz" "desklink-$version"
    sed -e "s|^source=.*|source=(\"desklink-$version.tar.gz\")|" -e 's|DeskLink-\$pkgver|desklink-$pkgver|g' \
      packaging/aur/desklink/PKGBUILD >"$work/PKGBUILD"
    chown -R builder "$work"
    cd "$work"
    su builder -c 'MAKEFLAGS=-j2 CARGO_BUILD_JOBS=2 PKGDEST="$PWD" makepkg --nodeps --nocheck'
    cp "desklink-$version"-*.pkg.tar.zst "$out/desklink-arch-x86_64.pkg.tar.zst" ;;

  *) echo "unknown distribution: $d" >&2; exit 1 ;;
esac
