// Safety: the harness's own page (sealed-run.mjs). It is no part of the vault's site, and no build of the site holds it.
import { accountNumber } from "../ui/src/derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "../ui/src/passkey/account-keys";
import { setPlace } from "../ui/src/place";
import * as session from "../ui/src/session";
import * as store from "../ui/src/store";

const asked = location.hash.slice(1);
setPlace({ own: true, suffix: "" });
await store.markOwnPage();
if (asked.startsWith("lock=")) {
    await store.lock(await session.idOf(asked.slice(5)));
} else {
    const chain = await session.chainId();
    const root = rootFrom(chain, new Uint8Array(64).fill(0x2a));
    const account = accountNumber(asked);
    await session.openWith(
        asked,
        vaultWrapKey(chain, root, account),
        new Uint8Array(16).fill(0x2a),
        false,
        false,
        false,
        vaultSecretOf(chain, root, account),
        false,
        { locks: store.locksOf(await store.load(await session.idOf(asked))), stamp: () => 1 },
        false,
        true,
    );
}
window.parent.postMessage({ harness: "seeded", asked }, "*");
