// THE SUPERVISOR'S CORE, MADE FOR AN ENTRY PAGE (gofractally/psibase#2444;
// packages/user/Home/SESSION-MODEL.md, Part E).
//
// ONE core, two entry pages. The core is host/frame.ts and what it uses
// (the broker and the plugins in the user's host, the signing rules, the
// session, the link to the vault). This file is how an entry page gets it:
// the same bridge to the key store for both, so that an app's page behaves
// the same under either. What an entry page adds is ONLY:
//   - which windows it hears (its own listener: the core has none);
//   - what it draws (the `Entry` it passes: host/presenter.ts).
// The headless entry (host-entry.ts, `/host.html`) passes nothing and draws
// nothing. The dock's entry (dock/main.ts, `/dock/`) says it is the dock.
import { type Entry, createClientPluginHost } from "./host/frame";
import { browserDoors, endSession, signOutOf } from "./host/sign-out";
import { noteLeft } from "./left-list";
import { serviceFromOrigin } from "./host/origin";
import { browserEnv, readIdentity } from "./host/token-reader";
import { signedButApart } from "./signed-mark";

/** The network's chain id, as `/common/chainid` answers (host.html asks for it with the script). */
export const chainId: Promise<string> = fetch("/common/chainid", { credentials: "same-origin" }).then((r) => {
    if (!r.ok) throw new Error(`the chain id could not be read (${r.status})`);
    return r.json() as Promise<string>;
});
// A failure is told to whoever awaits it, not to the console as unhandled.
chainId.catch(() => undefined);

/** The legacy supervisor, loaded and started when first needed (see above). */
let legacy: Promise<import("./supervisor").Supervisor> | undefined;
const legacySupervisor = () =>
    (legacy ??= (async () => {
        const { startLegacySupervisor } = await import("./legacy-start");
        return startLegacySupervisor();
    })().catch((e) => {
        // Not kept: the next use tries again.
        legacy = undefined;
        throw e;
    }));

/**
 * Where this frame is kept apart from the sign-in pages while the browser
 * is signed in (signed-mark.ts): which accounts the vault's frame beside it
 * holds grants of for `app` (`ks/held`, as it is; the vault names only
 * accounts whose keys its own page placed for that app). Asked as
 * Supervisor's own `host`, which is what this frame is. Elsewhere nothing
 * is asked and the vault's frame is not loaded for it.
 */
const held = async (app: string): Promise<unknown> => {
    if (!signedButApart()) return undefined;
    const { vaultRequest } = await import("./vault-client");
    const answer = await vaultRequest("host", "host", { op: "ks/held", app });
    return answer.ok ? answer.value : undefined;
};

/** The core for the entry page that calls this, once. `entry`: what that page says of itself (host/frame.ts `Entry`). */
export const makeCore = (entry: Entry = {}) =>
    createClientPluginHost(
    {
        identity: async (origin, expected) => {
            const app = serviceFromOrigin(origin);
            // `expected`: who frame.ts started the asking host for. The reader answers that user's token or nothing.
            if (app && expected) {
                const read = await readIdentity(app, expected, await chainId, browserEnv());
                if (read.ok) return read.identity;
                // No secret is in a reason (token-reader.ts).
                console.debug(`client host: the token is read the legacy way (${read.why})`);
            }
            return (await legacySupervisor()).hostIdentity(origin);
        },
        submit: async (origin, user, transaction) => (await legacySupervisor()).hostSubmit(origin, user, transaction),
        // Only where this frame is kept apart from the sign-in pages while the browser is signed in
        // (signed-mark.ts): elsewhere the legacy path is not loaded for it.
        seed: async (origin, again) => {
            if (signedButApart()) await (await legacySupervisor()).seedFor(origin, again);
        },
        held,
        // The app's own "Log out" (host/sign-out.ts): the key store's part by the legacy path, loaded for it.
        signOut: (origin) => signOutOf(origin, browserDoors(async (of) => endSession(of, await legacySupervisor()), noteLeft)),
    },
    chainId,
    entry,
);

