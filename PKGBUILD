# Build from a clean checkout of Mystify (including its vendored crates).
pkgname=mystify
pkgver=0.10.3
pkgrel=1
pkgdesc='Native GPU-rendered Spotify and local music client'
arch=('x86_64')
url='https://github.com/Angelydapeely56/Mystify'
license=('MIT' 'CC-BY-NC-SA-4.0' 'custom')
depends=('glibc' 'gcc-libs' 'alsa-lib' 'libpulse' 'openssl' 'dbus'
         'libxkbcommon' 'libxkbcommon-x11' 'wayland' 'libx11' 'libxcb'
         'vulkan-icd-loader' 'vulkan-driver' 'fontconfig' 'ca-certificates'
         'hicolor-icon-theme')
makedepends=('git' 'rust' 'pkgconf')
optdepends=('xdg-utils: opening URLs in your default browser')
options=('!debug' '!strip' '!lto')

prepare() {
  cd "$startdir"
  mkdir -p "$srcdir/mystify-source"
  git archive HEAD | bsdtar -xf - -C "$srcdir/mystify-source"
  cd "$srcdir/mystify-source"
  cargo fetch --locked --target x86_64-unknown-linux-gnu
}

pkgver() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' "$srcdir/mystify-source/Cargo.toml"
}

build() {
  cd "$srcdir/mystify-source"
  export CARGO_TARGET_DIR="$srcdir/target"
  export CARGO_PROFILE_RELEASE_LTO=thin
  export MYSTIFY_COMMIT="$(git -C "$startdir" rev-parse HEAD)"
  cargo build --frozen --release -p mystify
}

package() {
  cd "$srcdir/mystify-source"
  install -Dm755 "$srcdir/target/release/Mystify" "$pkgdir/usr/bin/mystify"
  install -Dm644 packaging/arch/mystify.desktop "$pkgdir/usr/share/applications/mystify.desktop"
  install -Dm644 assets/logo-256.png "$pkgdir/usr/share/icons/hicolor/256x256/apps/mystify.png"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  install -Dm644 crates/mystify-core/src/playplay/data/NOTICE.md "$pkgdir/usr/share/licenses/$pkgname/PLAYPLAY-NOTICE.md"
  install -Dm644 crates/mystify-core/src/readings/data/NOTICE.md "$pkgdir/usr/share/licenses/$pkgname/READINGS-NOTICE.md"
  install -Dm644 crates/mystify-core/src/cast/NOTICE.md "$pkgdir/usr/share/licenses/$pkgname/CAST-NOTICE.md"
}
