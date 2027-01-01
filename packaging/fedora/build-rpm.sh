#!/usr/bin/env bash
# Builds a Fedora RPM of Mystify from the current checkout.
#
#   ./packaging/fedora/build-rpm.sh
#
# The result lands in dist/fedora/.
# Needs: rpmbuild, cargo/rust >= 1.90, and the -devel packages listed in
# packaging/fedora/mystify.spec (gcc pkgconf alsa-lib pulseaudio-libs openssl
# dbus libxkbcommon wayland libX11 libxcb).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
spec="$root/packaging/fedora/mystify.spec"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)
topdir="${RPM_TOPDIR:-$HOME/rpmbuild}"

command -v rpmbuild >/dev/null || { echo "rpmbuild not found; install rpm-build" >&2; exit 1; }
[ -n "$version" ] || { echo "could not read version from Cargo.toml" >&2; exit 1; }

mkdir -p "$topdir/SOURCES" "$topdir/SPECS" "$topdir/BUILD" "$topdir/RPMS" "$topdir/SRPMS"

# Pack the working tree (tracked plus untracked, minus ignored) as
# Mystify-<version>/ like the GitHub tag tarball.
tarball="$topdir/SOURCES/mystify-$version.tar.gz"
(cd "$root" && git ls-files -z --cached --others --exclude-standard \
  | tar --null -T - --transform "s,^,Mystify-$version/," -czf "$tarball")

cp "$spec" "$topdir/SPECS/mystify.spec"
rpmbuild -bb --define "_topdir $topdir" "$topdir/SPECS/mystify.spec"

mkdir -p "$root/dist/fedora"
cp "$topdir"/RPMS/*/mystify-"$version"-*.rpm "$root/dist/fedora/"
echo "RPM written to $root/dist/fedora/"
ls -l "$root/dist/fedora/"
