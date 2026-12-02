// THE HOST-ONLY FRAME (`/host.html`): the supervisor origin's frame for a
// page that uses `clientPlugin()` and nothing of the legacy supervisor.
//
// It is the frame's side of the host of client plugins (host/frame.ts) and
// nothing else: it relays the page to the user's shared worker, says who
// the page's app is entered as, reads their token when the host asks, and
// has a transaction signed. It does NOT run the legacy supervisor's
// startup: no plugin loader, no prefetch, no plugin lists, no query of its
// own but the chain id.
//
// WHAT IS LOADED WHEN
//   at once      this file, host/frame.ts and what they import (the device's
//                record of accounts, the messages), and `/common/chainid`.
//   if the host  the user's token, by the direct reader (host/token-reader.ts:
//   asks for it  the legacy store's own records, read-only, with WebCrypto).
//                Only the FIRST frame of a user is asked.
//   only when    the LEGACY supervisor (./supervisor and its plugin loader),
//   needed       imported on first use, for two things:
//                  - the token, when the direct reader has no answer (it
//                    fails closed; see its rules);
//                  - SIGNING: a transaction is still signed by the legacy
//                    key store behind `transact` (`Supervisor.hostSubmit`),
//                    so the FIRST transaction of a page pays for loading the
//                    legacy path; the next ones do not.
//
// Nothing here is given to a page: the rules of host/frame.ts hold (the app
// is read from the origin of the window that posted, never from a message).
import { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { createClientPluginHost } from "./host/frame";
import { serviceFromOrigin } from "./host/origin";
import { browserEnv, readIdentity } from "./host/token-reader";
import { accountFor } from "./sign-in/device";

/** The network's chain id, as `/common/chainid` answers (host.html asks for it with the script). */
const chainId: Promise<string> = fetch("/common/chainid", { credentials: "same-origin" }).then((r) => {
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

const host = createClientPluginHost(
    {
        identity: async (origin) => {
            const app = serviceFromOrigin(origin);
            // Who the device's record says the app is entered as: the one frame.ts started the host for.
            const expected = (app && accountFor(app)) || "";
            if (app && expected) {
                const read = await readIdentity(app, expected, await chainId, browserEnv());
                if (read.ok) return read.identity;
                // No secret is in a reason (token-reader.ts).
                console.debug(`client host: the token is read the legacy way (${read.why})`);
            }
            return (await legacySupervisor()).hostIdentity(origin);
        },
        submit: async (origin, user, actions) => (await legacySupervisor()).hostSubmit(origin, user, actions),
    },
    chainId,
);

// As the legacy frame's `shouldHandleMessage` (main.ts): only the window
// that embeds this frame, only if it is the top window (or this origin's
// own page embeds it), only an origin of this network.
const rootHostname = new URL(siblingUrl()).hostname;
const embedded = (() => {
    try {
        return window.top?.location.origin === window.location.origin;
    } catch {
        return false;
    }
})();
const accepted = (event: MessageEvent) => {
    if (event.source !== window.parent || !(window.parent === window.top || embedded)) return false;
    try {
        const hostname = new URL(event.origin).hostname;
        return hostname === rootHostname || hostname.endsWith("." + rootHostname);
    } catch {
        return false;
    }
};

window.addEventListener("message", (event) => {
    if (!isClientPluginRequest(event.data)) return;
    if (!accepted(event)) {
        console.error("client host: a message from a window that is not this frame's page was refused");
        return;
    }
    host.handle(event);
});

// The page waits for this before it opens its channel. It says nothing but
// that this is the host-only frame and which messages it speaks.
if (window.parent !== window) window.parent.postMessage({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL }, "*");
