# Binary-only spec: the payload is staged by packaging/linux/stage.sh (see build-rpm.sh).
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
Name:           voidforge
Version:        %{ver}
Release:        1
Summary:        Secure disk wipe, format and data recovery
License:        MIT
URL:            https://github.com/D1se0/voidforge
BuildArch:      x86_64
AutoReqProv:    no
Requires:       webkit2gtk4.1, gtk3, polkit
Recommends:     smartmontools, nvme-cli
Suggests:       hdparm

%description
Safe by default (dry-run), system disks always refused, multi-step confirmation, hash-chained audit log.
The GUI is unprivileged; a polkit/sudo-elevated helper touches disks. Includes disk-type detection (HDD/SSD/NVMe),
SMART health and a visual recovery explorer.

%install
mkdir -p %{buildroot}
cp -a %{stage}/. %{buildroot}/

%files
%defattr(-,root,root,-)
/usr/bin/voidforge
/usr/bin/voidforge-gui
%dir /usr/lib/voidforge
/usr/lib/voidforge/voidforge-helper
/usr/share/polkit-1/actions/dev.voidforge.helper.policy
/usr/share/applications/voidforge.desktop
/usr/share/icons/hicolor/256x256/apps/voidforge.png
%dir /usr/share/doc/voidforge
/usr/share/doc/voidforge/*
/usr/share/keyrings/voidforge-archive-keyring.gpg

%changelog
* Sat Dec 12 2026 D1se0 <164921056+D1se0@users.noreply.github.com> - %{ver}-1
- See RELEASE_NOTES.md
