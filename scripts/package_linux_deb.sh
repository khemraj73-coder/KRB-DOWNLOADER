#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
# Build a directly installable .deb from the frozen bundle in build/KRB-DOWNLOADER.
set -euo pipefail
version="$(python -c 'from krb_downloader._meta import __version__; print(__version__)')"
root="$(mktemp -d)"
pkg="$root/krb-downloader_${version}_amd64"
mkdir -p "$pkg/DEBIAN" "$pkg/opt/krb-downloader" "$pkg/usr/bin" "$pkg/usr/share/applications" "$pkg/usr/share/icons/hicolor/256x256/apps"
cp -a build/KRB-DOWNLOADER/. "$pkg/opt/krb-downloader/"
ln -s /opt/krb-downloader/krb-downloader "$pkg/usr/bin/krb-downloader"
cp src/krb_downloader/assets/icons/krb-logo-256.png "$pkg/usr/share/icons/hicolor/256x256/apps/krb-downloader.png"
cat > "$pkg/usr/share/applications/krb-downloader.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=KRB DOWNLOADER
Comment=Privacy-first download manager by Khemraj Bhattarai
Exec=/usr/bin/krb-downloader
Icon=krb-downloader
Categories=Network;FileTransfer;
Terminal=false
DESK
cat > "$pkg/DEBIAN/control" <<CTRL
Package: krb-downloader
Version: ${version}
Section: net
Priority: optional
Architecture: amd64
Depends: libc6, python3-tk | tk8.6
Maintainer: Khemraj Bhattarai <Khemraj73@gmail.com>
Description: KRB DOWNLOADER - privacy-first download manager
 Nepali-first download manager: paste a link and download. No telemetry.
CTRL
chmod 0755 "$pkg/opt/krb-downloader/krb-downloader"
mkdir -p Output
dpkg-deb --root-owner-group --build "$pkg" "Output/KRB-DOWNLOADER-${version}-amd64.deb"
dpkg-deb --info "Output/KRB-DOWNLOADER-${version}-amd64.deb" | grep -q "Version: ${version}"
