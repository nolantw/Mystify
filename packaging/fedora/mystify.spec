# Fedora RPM spec for Mystify.
#
# Local build (creates the source tarball from this checkout first):
#   ./packaging/fedora/build-rpm.sh
#
# Or fetch the GitHub tag tarball yourself into ~/rpmbuild/SOURCES:
#   curl -L -o ~/rpmbuild/SOURCES/mystify-0.10.4.tar.gz \
#     https://github.com/Angelydapeely56/Mystify/archive/refs/tags/v0.10.4.tar.gz
#   rpmbuild -ba packaging/fedora/mystify.spec
#
# The binary is linked against system libraries (alsa, pulse, openssl, dbus,
# xkbcommon, wayland, X11, xcb), so rpmbuild pulls those from BuildRequires.
# Rust crates come from crates.io via Cargo.lock; pre-cache them with
# `cargo fetch --locked` before building offline.

Name:           mystify
Version:        0.10.4
Release:        1%{?dist}
Summary:        Native Spotify client written in Rust

License:        MIT AND CC-BY-NC-SA-4.0 AND OFL-1.1
URL:            https://github.com/Angelydapeely56/Mystify
# Tarball from https://github.com/Angelydapeely56/Mystify/archive/refs/tags/v%%{version}.tar.gz
# (rename to mystify-%%{version}.tar.gz, or let build-rpm.sh pack the checkout).
Source0:        mystify-%{version}.tar.gz

# No debuginfo: the release profile already sets strip = "symbols" and
# panic = "abort", so rpm's strip pass would only slow the build down.
%global debug_package %{nil}
%global __os_install_post %{nil}

BuildRequires:  cargo
BuildRequires:  rust >= 1.90
BuildRequires:  gcc
BuildRequires:  pkgconf-pkg-config
BuildRequires:  alsa-lib-devel
BuildRequires:  pulseaudio-libs-devel
BuildRequires:  openssl-devel
BuildRequires:  dbus-devel
BuildRequires:  libxkbcommon-devel
BuildRequires:  wayland-devel
BuildRequires:  libX11-devel
BuildRequires:  libxcb-devel

Requires:       hicolor-icon-theme
Requires:       desktop-file-utils

%description
Mystify is a native Spotify client with its own interface and no web view.
It includes playlists, local files, synced lyrics, equalizer, casting to
network speakers, and a compact mini player.

%prep
%autosetup -n Mystify-%{version}

%build
# Fedora's %build exports RUSTFLAGS with -Cdebuginfo=2 -Cstrip=none, which
# overrides the project's release profile (strip = "symbols") and makes the
# fat-LTO link eat gigabytes more RAM than a normal cargo release build.
unset RUSTFLAGS
cargo build --locked --release -p mystify

%install
install -Dm755 target/release/Mystify %{buildroot}%{_bindir}/Mystify
install -Dm644 packaging/linux/mystify.desktop %{buildroot}%{_datadir}/applications/mystify.desktop
install -Dm644 assets/logo-256.png %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/mystify.png

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/mystify.desktop

%post
update-desktop-database &> /dev/null || :

%postun
update-desktop-database &> /dev/null || :

%files
%license LICENSE THIRD_PARTY_LICENSES.md
%{_bindir}/Mystify
%{_datadir}/applications/mystify.desktop
%{_datadir}/icons/hicolor/256x256/apps/mystify.png

%changelog
* Thu Dec 31 2026 Hasnain <hasnain@users.noreply.github.com> - 0.10.3-1
- Initial Fedora RPM packaging for Mystify 0.10.3
