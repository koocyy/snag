#!/bin/sh
# Install snag on Linux or macOS:
#   curl -fsSL https://raw.githubusercontent.com/koocyy/snag/main/install.sh | sh
#
# Downloads the latest release for this system, checks its SHA-256 checksum
# and puts the snag program in ~/.local/bin. Settings:
#   SNAG_VERSION=0.1.0           install that version instead of the latest
#   SNAG_INSTALL_DIR=/some/dir   install there instead of ~/.local/bin
set -eu

repo=koocyy/snag

say() { printf 'snag: %s\n' "$*" >&2; }
fail() { say "$*"; exit 1; }

case "$(uname -s)" in
  Linux) os=unknown-linux-musl ;;
  Darwin) os=apple-darwin ;;
  *) fail "no build for $(uname -s). On Windows, use install.ps1 (see the README)." ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  aarch64 | arm64) arch=aarch64 ;;
  *) fail "no build for $(uname -m) processors." ;;
esac
# A shell running under Rosetta reports x86_64: install the native build.
if [ "$os" = apple-darwin ] && [ "$arch" = x86_64 ] \
  && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
  arch=aarch64
fi
name="snag-$arch-$os"

if [ -n "${SNAG_VERSION:-}" ]; then
  base="https://github.com/$repo/releases/download/v${SNAG_VERSION#v}"
else
  base="https://github.com/$repo/releases/latest/download"
fi
dir="${SNAG_INSTALL_DIR:-$HOME/.local/bin}"

if command -v curl > /dev/null 2>&1; then
  fetch() { curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1"; }
elif command -v wget > /dev/null 2>&1; then
  fetch() { wget -q --https-only -O "$2" "$1"; }
else
  fail "needs curl or wget."
fi
if command -v sha256sum > /dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d ' ' -f 1; }
elif command -v shasum > /dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
else
  fail "needs sha256sum or shasum to check the download."
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading $name"
fetch "$base/$name.tar.gz" "$tmp/$name.tar.gz" || fail "download failed: $base/$name.tar.gz"
fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || fail "download failed: $base/SHA256SUMS"

want=$(grep " $name.tar.gz\$" "$tmp/SHA256SUMS" | cut -d ' ' -f 1)
[ -n "$want" ] || fail "no checksum for $name.tar.gz"
[ "$(sha256 "$tmp/$name.tar.gz")" = "$want" ] || fail "checksum mismatch, the download is damaged. Nothing was installed."

tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
mkdir -p "$dir"
# Copy then rename, so a snag that's running keeps working.
cp "$tmp/$name/snag" "$dir/.snag.new"
chmod 755 "$dir/.snag.new"
mv -f "$dir/.snag.new" "$dir/snag"

say "installed $("$dir/snag" --version) to $dir/snag"
case ":$PATH:" in
  *":$dir:"*) say "run: snag" ;;
  *)
    say "$dir isn't on your PATH yet. Add this line to your ~/.bashrc or ~/.zshrc, then open a new terminal:"
    printf '\n  export PATH="%s:$PATH"\n\n' "$dir" >&2
    ;;
esac
