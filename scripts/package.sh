#!/usr/bin/env bash
# Builds target/package: a Debian package, and an archive with the same files for other Linuxes.
#
# Both need at least the glibc of the computer this runs on, so releases are built on Ubuntu 22.04.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
umask 022

scripts/build.sh

out=target/package
root=$out/root
doc=$root/usr/share/doc/pramen
rm -rf target/package
install -D target/release/pramen $root/usr/bin/pramen
version=$($root/usr/bin/pramen -V | cut -d ' ' -f 2)
# Debian sorts `~` before the end of a version, so that 1.0.0-rc.1 comes before 1.0.0.
debian_version=${version/-/\~}
maintainer='starvy <34771614+starvy@users.noreply.github.com>'
# The same commit gives the same archives.
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH

$root/usr/bin/pramen install-files $root/usr/share
install -d $doc
scripts/licences.py >$doc/third-party-licences
cp CHANGELOG.md $doc/
cat >$doc/changelog <<EOF
pramen ($debian_version) unstable; urgency=medium

  * See CHANGELOG.md.gz.

 -- $maintainer  $(LC_ALL=C date --utc --rfc-email --date="@$SOURCE_DATE_EPOCH")
EOF
cat >$doc/copyright <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: pramen
Source: https://github.com/starvy/pramen

Files: *
Copyright: 2026 starvy
License: Apache-2.0
 The full text is in /usr/share/common-licenses/Apache-2.0 on Debian, and at
 https://www.apache.org/licenses/LICENSE-2.0
Comment: What others wrote and is compiled in has licences of its own, see
 third-party-licences.gz.
EOF
gzip -9n $root/usr/share/man/man1/*.1 $doc/CHANGELOG.md $doc/changelog $doc/third-party-licences

name=pramen-$version-$(uname -m)-linux
tar --create --directory $root/usr --transform "s,^\.,$name," --sort=name --mtime="@$SOURCE_DATE_EPOCH" \
    --owner=0 --group=0 --numeric-owner . | gzip -9n >"$out/$name.tar.gz"

# Finds the libraries the program loads and the versions it needs of them.
mkdir -p $out/shlibs/debian
touch $out/shlibs/debian/control
depends=$(cd $out/shlibs && dpkg-shlibdeps -O ../root/usr/bin/pramen | sed 's/^shlibs:Depends=//')

mkdir $root/DEBIAN
(cd $root && find usr -type f -print0 | sort -z | xargs -0 md5sum) >$root/DEBIAN/md5sums
architecture=$(dpkg --print-architecture)
cat >$root/DEBIAN/control <<EOF
Package: pramen
Version: $debian_version
Architecture: $architecture
Maintainer: $maintainer
Installed-Size: $(du -sk $root/usr | cut -f 1)
Depends: $depends
Suggests: nodejs, npm
Section: misc
Priority: optional
Homepage: https://github.com/starvy/pramen
Description: evidence-first genealogy for people and AI agents
 Keeps what records say apart from what is concluded from them, and every
 change with its author and reason. Works in a browser, in a shell and with
 any agent that speaks MCP. A project is a folder on this computer.
 .
 Node.js is only needed to build a website of the family.
EOF
dpkg-deb --root-owner-group -Zxz --build $root "$out/pramen_${debian_version}_$architecture.deb"

rm -r $out/shlibs $root
(cd $out && sha256sum -- *)
