#!/bin/sh
set -eu

deb=${1:?pass the amd64 DEB}
bundle=${2:?pass the output bundle path}
id=ru.spolzermod.yamusic_rs
runtime_branch=25.08

[ "$(dpkg-deb -f "$deb" Architecture)" = amd64 ]
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
build=$work/build
dpkg-deb -x "$deb" "$work/payload"
mkdir -p "$build/usr" "$build/var"
mv "$work/payload/usr" "$build/files"

printf '[Application]\nname=%s\nruntime=org.freedesktop.Platform/x86_64/%s\nsdk=org.freedesktop.Sdk/x86_64/%s\ncommand=yamusic-rs\n' \
    "$id" "$runtime_branch" "$runtime_branch" > "$build/metadata"
desktop=$build/files/share/applications
sed -e "s/^Icon=yamusic-rs$/Icon=$id/" -e "s/^StartupWMClass=yamusic-rs$/StartupWMClass=$id/" \
    "$desktop/yamusic-rs.desktop" > "$desktop/$id.desktop"
rm "$desktop/yamusic-rs.desktop"
find "$build/files/share/icons" -name yamusic-rs.png | while IFS= read -r icon; do
    mv "$icon" "${icon%/*}/$id.png"
done
desktop-file-validate "$desktop/$id.desktop"

flatpak build-finish --share=network --share=ipc --socket=wayland --socket=fallback-x11 \
    --socket=pulseaudio --device=dri --talk-name=org.freedesktop.secrets --own-name=org.mpris.MediaPlayer2.yamusic_rs "$build"
flatpak build-export --disable-sandbox --arch=x86_64 "$work/repo" "$build" stable
mkdir -p "$(dirname "$bundle")"
flatpak build-bundle --arch=x86_64 --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$bundle" "$id" stable
