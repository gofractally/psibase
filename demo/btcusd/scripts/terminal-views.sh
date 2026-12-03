#!/bin/bash
# Uploads the terminal's landing page (www: client plugin + view) and the terminal views of the wallet, Symbols and
# Profiles to their apps' own sites on the demo chain (as the earlier clpsi demo did: head builds these modules for
# clpsi but no package carries them yet). The Exchange's own modules are NOT touched: they come from Exchange.psi.
. "$(dirname "$0")/../env.sh"
M=$D/build-out/terminal
for app in www tokens2 symbol profiles; do
    $D/refuel.sh $app 10000 > /dev/null
    for file in client-plugin.wasm cli.view.wasm; do
        [ -e $M/$app/$file ] || continue
        P upload -S $app -t application/wasm $M/$app/$file /$file > /dev/null && echo "  $app/$file $(shasum -a 256 $M/$app/$file | cut -c1-12) on $app's site"
    done
done
