#!/bin/sh
# Copy the trusted, locally compiled server, its ELF interpreter and linked
# libraries only. Keep the layout used by the build's dynamic linker.
set -eu
umask 022
binary=${1:?expected release binary}
root=${2:?expected fresh output directory}
mkdir "$root"
chmod 755 "$root"
install -Dm755 "$binary" "$root/usr/local/bin/posql-server"
deps=$(ldd "$binary")
if echo "$deps" | grep -q 'not found'; then
    echo "Could not resolve runtime dependencies" >&2
    exit 1
fi
echo "$deps" | awk '$2 == "=>" && $3 ~ /^\// { print $3 }
                     $1 ~ /^\// { print $1 }' |
while read -r library; do
    install -Dm755 "$library" "$root$library"
done
mkdir "$root/etc"
printf 'hosts: files dns\n' > "$root/etc/nsswitch.conf"
