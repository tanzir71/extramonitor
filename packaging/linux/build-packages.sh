#!/usr/bin/env bash
# Build ExtraMonitor .deb (Ubuntu/Debian) and .rpm (Fedora/RHEL) packages in Ubuntu 24.04.
set -euo pipefail

VERSION="${1:-1.0.0}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${ROOT}/dist"
mkdir -p "${OUT}"

echo "==> Building Linux release binaries (od-sender, extramonitord)"
(cd "${ROOT}/linux" && cargo build --release -p od-sender)
(cd "${ROOT}/engine" && cargo build --release)

BIN_ENGINE="${ROOT}/engine/target/release/extramonitord"
BIN_SENDER="${ROOT}/linux/target/release/od-sender"

# ---------------- DEB ----------------
DEB_STAGE="${OUT}/deb-stage"
rm -rf "${DEB_STAGE}"
mkdir -p \
  "${DEB_STAGE}/DEBIAN" \
  "${DEB_STAGE}/usr/bin" \
  "${DEB_STAGE}/usr/lib/udev/rules.d" \
  "${DEB_STAGE}/usr/share/polkit-1/actions" \
  "${DEB_STAGE}/usr/lib/systemd/user" \
  "${DEB_STAGE}/usr/share/applications" \
  "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps" \
  "${DEB_STAGE}/usr/share/doc/extramonitor"

install -m 755 "${BIN_ENGINE}" "${DEB_STAGE}/usr/bin/extramonitord"
install -m 755 "${BIN_SENDER}" "${DEB_STAGE}/usr/bin/od-sender"
install -m 644 "${ROOT}/packaging/linux/60-extramonitor.rules" "${DEB_STAGE}/usr/lib/udev/rules.d/60-extramonitor.rules"
install -m 644 "${ROOT}/packaging/linux/io.github.tanzir71.extramonitor.policy" "${DEB_STAGE}/usr/share/polkit-1/actions/io.github.tanzir71.extramonitor.policy"
install -m 644 "${ROOT}/packaging/linux/extramonitord.service" "${DEB_STAGE}/usr/lib/systemd/user/extramonitord.service"
install -m 644 "${ROOT}/packaging/linux/io.github.tanzir71.extramonitor.desktop" "${DEB_STAGE}/usr/share/applications/io.github.tanzir71.extramonitor.desktop"
install -m 644 "${ROOT}/handover/assets/mark.svg" "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps/io.github.tanzir71.extramonitor.svg"
install -m 644 "${ROOT}/LICENSE" "${DEB_STAGE}/usr/share/doc/extramonitor/LICENSE"
install -m 644 "${ROOT}/NOTICE.md" "${DEB_STAGE}/usr/share/doc/extramonitor/NOTICE.md"

cat > "${DEB_STAGE}/DEBIAN/control" <<EOF
Package: extramonitor
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Tanzir <tanzir71@users.noreply.github.com>
Homepage: https://tanzir71.github.io/extramonitor/
Depends: libc6 (>= 2.38), libpipewire-0.3-0t64 | libpipewire-0.3-0, libva2, libva-drm2, libdrm2
Description: Use a tablet, phone, iPad, Mac or old laptop as a second monitor
 ExtraMonitor extends your Linux desktop onto an Android tablet, iPad, Mac,
 Chromebook, phone or old laptop over Wi-Fi or USB cable, encrypted with TLS 1.3.
EOF

cat > "${DEB_STAGE}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules 2>/dev/null || true
fi
EOF
chmod 755 "${DEB_STAGE}/DEBIAN/postinst"

DEB_FILE="${OUT}/ExtraMonitor-${VERSION}-linux-amd64.deb"
dpkg-deb --build --root-owner-group "${DEB_STAGE}" "${DEB_FILE}"
rm -rf "${DEB_STAGE}"
echo "==> Built ${DEB_FILE}"

# ---------------- RPM (if rpmbuild is installed) ----------------
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="${OUT}/rpmbuild"
  rm -rf "${RPM_TOP}"
  mkdir -p "${RPM_TOP}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  cat > "${RPM_TOP}/SPECS/extramonitor.spec" <<EOF
Name:           extramonitor
Version:        ${VERSION}
Release:        1%{?dist}
Summary:        Use a tablet, phone, iPad, Mac or old laptop as a second monitor
License:        GPL-3.0-only
URL:            https://tanzir71.github.io/extramonitor/
BuildArch:      x86_64

%description
ExtraMonitor extends your Linux desktop onto an Android tablet, iPad, Mac,
Chromebook, phone or old laptop over Wi-Fi or USB cable, encrypted with TLS 1.3.

%install
install -Dm755 ${BIN_ENGINE} %{buildroot}/usr/bin/extramonitord
install -Dm755 ${BIN_SENDER} %{buildroot}/usr/bin/od-sender
install -Dm644 ${ROOT}/packaging/linux/60-extramonitor.rules %{buildroot}/usr/lib/udev/rules.d/60-extramonitor.rules
install -Dm644 ${ROOT}/packaging/linux/io.github.tanzir71.extramonitor.policy %{buildroot}/usr/share/polkit-1/actions/io.github.tanzir71.extramonitor.policy
install -Dm644 ${ROOT}/packaging/linux/extramonitord.service %{buildroot}/usr/lib/systemd/user/extramonitord.service
install -Dm644 ${ROOT}/packaging/linux/io.github.tanzir71.extramonitor.desktop %{buildroot}/usr/share/applications/io.github.tanzir71.extramonitor.desktop
install -Dm644 ${ROOT}/handover/assets/mark.svg %{buildroot}/usr/share/icons/hicolor/scalable/apps/io.github.tanzir71.extramonitor.svg
install -Dm644 ${ROOT}/LICENSE %{buildroot}/usr/share/doc/extramonitor/LICENSE
install -Dm644 ${ROOT}/NOTICE.md %{buildroot}/usr/share/doc/extramonitor/NOTICE.md

%files
/usr/bin/extramonitord
/usr/bin/od-sender
/usr/lib/udev/rules.d/60-extramonitor.rules
/usr/share/polkit-1/actions/io.github.tanzir71.extramonitor.policy
/usr/lib/systemd/user/extramonitord.service
/usr/share/applications/io.github.tanzir71.extramonitor.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.tanzir71.extramonitor.svg
/usr/share/doc/extramonitor/LICENSE
/usr/share/doc/extramonitor/NOTICE.md
EOF
  rpmbuild --define "_topdir ${RPM_TOP}" -bb "${RPM_TOP}/SPECS/extramonitor.spec"
  cp "${RPM_TOP}"/RPMS/x86_64/extramonitor-*.rpm "${OUT}/ExtraMonitor-${VERSION}-linux-x86_64.rpm"
  rm -rf "${RPM_TOP}"
  echo "==> Built ${OUT}/ExtraMonitor-${VERSION}-linux-x86_64.rpm"
fi
