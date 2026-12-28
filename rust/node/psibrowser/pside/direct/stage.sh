#!/bin/bash
# Assemble an unsigned editor test tree without modifying the base desktop.
set -euo pipefail
umask 077
if [ "$#" -ne 4 ]; then
    echo "usage: bash stage.sh PROFILE_RESOURCES PSIDE_SITE NEXT_PREFIX NEW_DIRECTORY" >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd -P)
base=$(cd "$1" && pwd -P)
site=$(cd "$2" && pwd -P)
node=$(cd "$3" && pwd -P)
packages="$node/share/psibase/packages"
for file in "$base"/host/{actions,identity,native-sdk,source-packages,package-cache,gateway}.mjs \
            "$site"/{developer-view,source-fork,deploy-panel,publish,deploy,pside}.mjs \
            "$node"/bin/{psinode-rs,psibase} "$packages"/{Home.psi,CommonApi.psi,Supervisor.psi,index.json}; do
    test -f "$file" || { echo "Missing staging input $file" >&2; exit 1; }
done
mkdir "$4"
out=$(cd "$4" && pwd -P)
case "$out/" in
    "$base/"*|"$site/"*|"$node/"*) rmdir "$out"; echo "Choose an independent output directory" >&2; exit 1;;
esac
cp -R "$base"/{runtime,bin,lib,host} "$out/"
mkdir -p "$out/share/psibase"
cp -R "$packages" "$out/share/psibase/"
cp "$node"/bin/{psinode-rs,psibase} "$out/bin/"
cp "$site"/{developer-view,source-fork,deploy-panel,publish,deploy,pside}.mjs "$out/lib/PsiDE/"
cp "$here"/../host/*.mjs "$out/host/"
cd "$out"
# git apply must operate here even when a staging directory is inside a checkout.
export GIT_CEILING_DIRECTORIES="$(dirname "$out")"
git apply --check "$here/desktop.patch"
git apply "$here/desktop.patch"
"$out/runtime/node" --test host/{deploy,source}.test.mjs
