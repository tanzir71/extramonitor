#!/usr/bin/env bash
set -euo pipefail
VERSION="${1:-1.0.0}"
ROOT="/work"
OUT="/work/dist"
if ! command -v rpmbuild >/dev/null 2>&1; then
  apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq rpm >/dev/null
fi
RPM_TOP="/tmp/rpmbuild"
rm -rf "${RPM_TOP}"
mkdir -p "${RPM_TOP}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
cat > "${RPM_TOP}/SPECS/extramonitor.spec" <<EOF
Name:           extramonitor
Version:        ${VERSION}
Release:        1
Summary:        Use a tablet, phone, iPad, Mac or old laptop as a second monitor
License:        GPL-3.0-only
URL:            https://tanzir71.github.io/extramonitor/
BuildArch:      x86_64
%define _build_id_links none

%description
ExtraMonitor extends your Linux desktop onto an Android tablet, iPad, Mac,
Chromebook, phone or old laptop over Wi-Fi or USB cable, encrypted with TLS 1.3.

%install
install -Dm755 ${ROOT}/engine/target/release/extramonitord %{buildroot}/usr/bin/extramonitord
install -Dm755 ${ROOT}/linux/target/release/od-sender %{buildroot}/usr/bin/od-sender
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
cp "${RPM_TOP}"/RPMS/x86_64/extramonitor-*.rpm "${OUT}/extramonitor-${VERSION}.x86_64.rpm"
ls -lh "${OUT}/extramonitor-${VERSION}.x86_64.rpm"
