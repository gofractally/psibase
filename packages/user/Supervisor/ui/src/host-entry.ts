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
//   when a page  who its app is entered as and the accounts connected to it,
//   opens, asks  by the session reader (host/session-reader.ts: the same
//   `session`,   records, read-only, with WebCrypto). No answer is told to
//   or the       the page as `unavailable`; the legacy path is NOT loaded
//   store        for it.
//   changes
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

import { answerEntered, enteredMessage, handToVault } from "./entered-message";
import { askChainId } from "./host/chain-id";
import { createClientPluginHost } from "./host/frame";
import { helloAnswers, isDockEraseRequest } from "./host/erase-dock";
import { isDockOutsideRequest } from "./host/outside-dock";
import { isDockBackgroundRequest } from "./host/background-dock";
import { isDockSignedRequest } from "./host/signed-dock";
import { ownRows } from "./host/signed-reader";
import { endSession, endSessionAs, signOutOf } from "./host/sign-out";
import { frameDoors } from "./host/sign-out-frame";
import { frameIdentity } from "./host/identity-frame";
import { DOCK_APP, ofThisNetwork, requireDockForSubmit, originOfApp, serviceFromOrigin, underDock } from "./host/origin";
import type { PressedRow } from "./host/publish-roots";
import { seesOwnPage, signedButApart, takesUp, vaultSaid } from "./signed-mark";

/** The network's chain id, as `/common/chainid` answers: asked of the node itself, once, as this script starts (host/chain-id.ts). */
const chainId: Promise<string> = askChainId();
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
    // (Where the vault's frame says it is not kept apart, neither is this one, and it is not asked again: signed-mark.ts `vaultSaid`.)
    if (answer.ok) vaultSaid(answer.value);
    return answer.ok ? answer.value : undefined;
};

/**
 * The vault's frame beside this one seals or opens an app's data FOR THE APP'S PAGE (host/seal.ts decided whose).
 * Asked as Supervisor's own `host`; it asks the person nothing. The page's protocol has the data as hex: the door
 * (./vault-door.ts) turns it into the bytes the message carries, and the answer's bytes into hex.
 */
const seal = async (op: "ks/seal" | "ks/open", account: string, app: string, name: string, data: string) => {
    const { hostAsksInText } = await import("./vault-door");
    return hostAsksInText(op === "ks/seal" ? { op, account, app, name, data } : { op, account, app, name, sealed: data });
};

/**
 * The vault's frame beside this one uses `account`'s key in an app for that app's plugin (host/app-keys.ts decided
 * the app; the account is this frame's user). Asked as Supervisor's own `host`; it asks the person nothing. The
 * request holds its bytes as bytes (the host made them of the call's arguments) and is handed to the vault's frame
 * as it is, and so is its answer.
 */
const appKeys = async (account: string, request: import("./host/app-keys").AppKeyRequest) => (await import("./vault-client")).vaultRequest("host", "host", { ...request, account });

/** The account's preferences from its own files (host/user-preferences.ts): the file fetched, opened by the vault's frame. */
const preferencesOfAccount = async (account: string, token: () => Promise<string | undefined>) => {
    const [{ readPreferences, openedByVault }, { filesDoor }, { vaultRequest }] = await Promise.all([import("./host/user-preferences"), import("./host/files-door"), import("./vault-client")]);
    return readPreferences(account, {
        // (The signed-in user's token goes with the read: a gated node asks who reads.)
        file: async (of, path, most) => filesDoor(of, path, most, await token().catch(() => undefined)),
        // (Asked as Supervisor's own `host`, with the file's bytes as they are.)
        open: openedByVault((request) => vaultRequest("host", "host", request)),
    });
};

/**
 * THE DEVICE LEARNS THE ACCOUNT'S PREFERENCES where it keeps nothing of them (a page at its own address, on a device
 * whose dock never ran for the account): read once, kept in the network's cookie by the library's own writer, never
 * over what the device already has. A locked vault, no file: nothing is learnt and the next page tries again.
 */
const learning = new Set<string>();
const learn = (account: string, token: () => Promise<string | undefined>) => {
    if (learning.has(account)) return;
    learning.add(account);
    void (async () => {
        const { lacksPreferences, learnPreferences } = await import("@psibase/common-lib");
        if (!lacksPreferences(account)) return;
        const found = await preferencesOfAccount(account, token);
        if (found) learnPreferences(account, found);
    })()
        .catch(() => undefined)
        .finally(() => learning.delete(account));
};

/** THE ACCOUNT'S OWN PUBLISHED KEYS (host/publish-roots.ts `keyRowsAsked`), for the dock's `key-rows` request and for nothing else. */
const keyRows = async (account: string, token: () => Promise<string | undefined>, row: PressedRow | undefined, press: boolean, marked: boolean) => {
    const chain = await chainId;
    const [{ keyRowsAsked }, { rootsDoors }, { vaultRequest }] = await Promise.all([import("./host/publish-roots"), import("./host/publish-roots-doors"), import("./vault-client")]);
    // (The vault's frame is asked as Supervisor's own `host`, and its answers' bytes are handed on as they are: the
    // account's keys to be compared with the chain's, and the signature.)
    const vault = (request: Record<string, unknown>) => vaultRequest("host", "host", request);
    return keyRowsAsked(account, row, press, rootsDoors(chain, token, vault, vault), marked);
};

const host = createClientPluginHost(
    {
        // The direct reader first, by the page's own app; the legacy key store, loaded for it, only where that reader has
        // no answer. (The rule is the same for both frames: host/identity-frame.ts.)
        identity: (origin, expected) => frameIdentity(origin, expected, chainId, async (of) => (await legacySupervisor()).hostIdentity(of)),
        submit: async (origin, user, transaction, told, checked) => {
            // WHILE A ROLE IS IN USE the dock unwinds the send and nothing is signed here (host/roles-submit.ts).
            // Asked only for an app the dock shows, after the door passed the transaction: by the dock's ONE frame,
            // for a channel it carries for that app (`view`: the app; the origin is the dock's, and its page is this
            // frame's parent at the top); or by the frame of an app's page under the dock (host/origin.ts `underDock`).
            requireDockForSubmit(origin);
            const from = serviceFromOrigin(origin);
            const carried = from === DOCK_APP && window.parent === window.top && transaction.view !== undefined && transaction.view !== DOCK_APP;
            // (An auth service of an account on the stack acts for the person: signed as ever, and nobody is asked.)
            const app = told === null ? undefined : carried ? transaction.view : undefined;
            const { whereItGoes } = await import("./host/acting");
            let dockSays: boolean | undefined;
            let said: import("./host/roles-submit").RoleSubmitted | undefined;
            let callAnswer: typeof import("./host/roles-submit").callAnswer | undefined;
            if (app) {
                const dock = origin;
                const { submitInRole } = await import("./host/roles-submit");
                callAnswer = (await import("./host/roles-submit")).callAnswer;
                // WHAT THE DOCK IS HANDED IS HELD TO THE DOOR'S ANSWER (host/roles-handed.ts): the checked actions and no
                // other, each with the app whose plugin added it. (What may not be handed over is not: the dock is asked
                // with nothing, and refuses it in words.)
                const hand = (await import("./host/roles-handed")).forDock(transaction, app, user, told, checked);
                const answer = await submitInRole(
                    {
                        post: (message) => window.top?.postMessage(message, dock),
                        hear: (heard) => {
                            const on = (event: MessageEvent) => {
                                if (event.source === window.top && event.origin === dock) heard(event.data);
                            };
                            window.addEventListener("message", on);
                            return () => window.removeEventListener("message", on);
                        },
                        timer: (then, ms) => {
                            const t = setTimeout(then, ms);
                            return () => clearTimeout(t);
                        },
                    },
                    app,
                    user,
                    hand.actions,
                    told || undefined,
                    hand.joined,
                );
                dockSays = answer.answered ? answer.role : undefined;
                said = answer;
                if (answer.role && hand.no) throw new Error(`Nothing was sent: ${hand.no}`);
            }
            // WHAT A PLUGIN MADE AS A ROLE NEVER REACHES THE VAULT WITH THE PERSON'S KEY (host/acting.ts).
            const goes = whereItGoes(!!told, dockSays);
            if (goes === "nothing") throw new Error(told ? "Nothing was sent: this was made for an account you act as, and the dock did not take it" : "Nothing was sent: you are acting as another account now. Load the page again");
            if (goes === "dock") {
                // (A send that became a proposal is NOT answered as done: roles-submit.ts `callAnswer`.)
                const answer = callAnswer ? callAnswer(said) : { sent: false as const, message: "Nothing was sent" };
                if (!answer.sent) throw new Error(answer.message);
                // (No block of this frame's: the transaction that went out is the dock's, as the person.)
                return { block: 0, floor: 0 };
            }
            return (await legacySupervisor()).hostSubmit(origin, user, transaction);
        },
        // A send in a role, unwound by the dock (supervisor.ts `rolesWrap`, `rolesSend`): calls of the legacy kind.
        rolesWrap: async (origin, account, parent, actions, said) => (await legacySupervisor()).rolesWrap(origin, account, parent, actions, said),
        rolesSend: async (origin, person, account, actions) => (await legacySupervisor()).rolesSend(origin, person, account, actions),
        rolesRender: async (origin, action) => (await legacySupervisor()).rolesRender(origin, action),
        rolesWorking: async (origin, account, action) => (await legacySupervisor()).rolesWorking(origin, account, action),
        rolesAuthOf: async (origin, account) => (await legacySupervisor()).rolesAuthOf(origin, account),
        rolesLevel: async (origin, account, person, atLeast) => (await legacySupervisor()).rolesLevel(origin, account, person, atLeast),
        // Only where this frame is kept apart from the sign-in pages while the browser is signed in
        // (signed-mark.ts), or where the key store's record of who the app is entered as is behind the sign-in
        // pages' (host/entered-as.ts `behind`): elsewhere the legacy path is not loaded for it.
        seed: async (origin, again, behind) => {
            if (takesUp(signedButApart(), behind)) await (await legacySupervisor()).seedFor(origin, again);
        },
        held,
        seal,
        appKeys,
        preferences: preferencesOfAccount,
        learn,
        keyRows,
        // The app's own "Log out" (host/sign-out.ts): the key store's part by the legacy path, loaded for it.
        // (From the dock's page it is the person's: the same part for every other app entered as that account, `endSessionAs`.)
        // (What is noted, dropped and told the vault is the same for both frames: host/sign-out-frame.ts.)
        signOut: (origin) => signOutOf(origin, frameDoors(async (of) => endSession(of, await legacySupervisor()), async (app, account) => endSessionAs(app, account, await legacySupervisor()), async (request) => (await import("./vault-client")).vaultRequest("host", "host", request))),
    },
    chainId,
);

// THE USER'S LIST OF OUTSIDE HOSTS, FOR A DEVELOPER AND A TEST (gofractally/psibase#2456): the list
// (host/outside-store.ts) is read and changed from HERE, the context of this frame:
// `outsideHosts.list(user)` and `outsideHosts.set(user, app, via, host, allowed)` in the browser's console
// with this frame chosen, or a test's script evaluated in it. A page of an app is of another origin and
// cannot reach this object; a plugin is a wasm module with no access to any object; no host call leads to it.
// The one message that reaches the list is the dock's top page's, for the app of its own channel
// (host/outside-dock.ts: `outside-list`, `outside-add`, `outside-remove`).
(globalThis as { outsideHosts?: unknown }).outsideHosts = {
    list: async (user: string) => (await import("./host/outside-store")).idbOutside(indexedDB).list(await chainId, user),
    set: async (user: string, app: string, via: string, host: string, allowed: boolean) =>
        (await import("./host/outside-store")).idbOutside(indexedDB).set(await chainId, user, app, via, host, allowed),
};

// THE PERSON'S BACKGROUND SWITCHES, FOR A DEVELOPER AND A TEST (../BACKGROUND-SEND.md): read and turned from
// HERE, the context of this frame, as the list of outside hosts is above: `backgroundSends.list(user)` and
// `backgroundSends.set(user, app, on, reason?)` (an app that never asked gets a row, with the reason given or
// none). A page of an app is of another origin and cannot reach this object; a plugin is a wasm module with no
// objects; no host call sets a switch. The messages that reach the switches are the dock's top page's
// (host/background-dock.ts).
let backgroundSends: Promise<import("./host/background-store").BackgroundStore> | undefined;
const switches = () => (backgroundSends ??= import("./host/background-store").then((m) => m.idbBackground(indexedDB)));
(globalThis as { backgroundSends?: unknown }).backgroundSends = {
    list: async (user: string) => (await switches()).list(await chainId, user),
    set: async (user: string, app: string, on: boolean, reason?: string) => (await switches()).set(await chainId, user, app, on, reason),
};

// THE LOG OF WHAT THIS BROWSER SENT, FOR A DEVELOPER AND A TEST (host/signed-rows.ts): read, and an app's leave to
// read it given or taken back, from HERE, the context of this frame, as the list above is: `signedLog.rows(user)`,
// `signedLog.readers(user)`, `signedLog.setReader(user, app, allowed)` and `signedLog.forgetReader(user, app)` (as
// if the app never asked) in the browser's console with this frame chosen, or a test's script evaluated in it. No
// page of an app and no plugin can reach this object. The messages that give an app leave are the dock's top
// page's (host/signed-dock.ts). A ROW IS HANDED OUT HERE AS IT LEAVES FOR A PAGE, with its bytes as the log keeps
// them (host/signed-reader.ts `ownRows`): what is proven of it, never the node's proof.
(globalThis as { signedLog?: unknown }).signedLog = {
    rows: async (user: string, options?: { before?: number; limit?: number }) => {
        const rows = await import("./host/signed-rows");
        await rows.foldNoted({ chain: () => chainId, store: rows.browserSigned() }).catch(() => undefined);
        return ownRows(rows.browserSigned(), await chainId, user, options);
    },
    readers: async (user: string) => (await import("./host/signed-rows")).browserSigned().readers(await chainId, user),
    setReader: async (user: string, app: string, allowed: boolean) => (await import("./host/signed-rows")).browserSigned().setReader(await chainId, user, app, allowed),
    forgetReader: async (user: string, app: string) => (await import("./host/signed-rows")).browserSigned().forgetReader(await chainId, user, app),
};

// As the legacy frame's `shouldHandleMessage` (main.ts): only the window
// that embeds this frame, only if it is the top window (or this origin's
// own page embeds it), only an origin of this network. Stricter than that
// one in two ways: the scheme and the port must be this frame's own.
const embedded = (() => {
    try {
        return window.top?.location.origin === window.location.origin;
    } catch {
        return false;
    }
})();
const accepted = (event: MessageEvent) => {
    // (Or the dock's page is the top window and this frame's page is the app it shows: host/origin.ts `underDock`,
    // which says why the rule is there and why that is admitted.)
    if (event.source !== window.parent || !(window.parent === window.top || embedded || underDock())) return false;
    // This network's root or an app of it, in this frame's own scheme and port (origin.ts).
    return ofThisNetwork(event.origin);
};

let posting = false;
window.addEventListener("message", (event) => {
    if (event.data?.type !== "dock/submit-proved" || window.parent !== window.top ||
        !accepted(event) || event.origin !== originOfApp(DOCK_APP) || event.ports.length !== 1) return;
    const [port] = event.ports;
    const { app, signed, person } = event.data;
    const node = originOfApp("transact");
    if (posting || !node || typeof app !== "string" || !originOfApp(app) ||
        (person !== undefined && (typeof person !== "string" || !person || person.length > 64))) {
        port.postMessage({ status: 0 });
        port.close();
        return;
    }
    posting = true;
    void import("./host/proved").then(({ submitProved }) => submitProved(node, app, signed, person))
        .then((reply) => port.postMessage(reply), () => port.postMessage({ status: 0 }))
        .finally(() => {
            posting = false;
            port.close();
        });
});

/**
 * One of the dock's three questions of an enrollment, answered with this frame's own hands (host/enroll.ts says what
 * each is, and what it answers): this origin's storage and its databases, as this frame sees them; the sign-up
 * service's `/status`, asked with no token; the vault's frame beside this one, asked as Supervisor's own `host`; and
 * the auth service's record of the new name, asked as this browser's guest where it has a guest session
 * (guest-session.ts `guestBearerFor`: the session the sign-in page made for the new passkey).
 */
const enrollAnswer = async (ask: unknown) => {
    const [{ answerEnroll }, { answerOf }, { guestBearerFor }, { vaultRequest }, { AUTH_SERVICE, RECORD_PATH, RECORD_TYPE, recordOf, recordRequest }] = await Promise.all([
        import("./host/enroll"),
        import("./sign-in/new-here"),
        import("./guest-session"),
        import("./vault-client"),
        import("../../../Vault/ui/src/auth-record"),
    ]);
    const [signup, auth] = [originOfApp("x-signup"), originOfApp(AUTH_SERVICE)];
    // (Both are there: the listener below takes a question only from an origin of this network, made the same way.)
    if (!signup || !auth) throw new Error("this frame has no network");
    const vault = (request: Record<string, unknown>) => vaultRequest("host", "host", request);
    return answerEnroll(ask, {
        kept: window.localStorage,
        idb: window.indexedDB,
        now: () => Date.now(),
        seesOwnPage,
        status: () => answerOf(fetch(`${signup}/status`, { cache: "no-store" })),
        madeKeys: (name) => vault({ op: "ks/made-keys", account: name }),
        vaultApart: async () => {
            const answer = await vault({ op: "ks/held", app: DOCK_APP });
            const partition = answer.ok ? (answer.value as { partition?: unknown } | null)?.partition : undefined;
            return typeof partition === "boolean" ? partition : undefined;
        },
        record: async (name) => {
            const token = guestBearerFor(auth);
            const res = await fetch(`${auth}${RECORD_PATH}`, {
                method: "POST",
                cache: "no-store",
                headers: { "Content-Type": RECORD_TYPE, ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                body: recordRequest(name) as BodyInit,
            });
            if (!res.ok) throw new Error("the account's record was not answered");
            return recordOf(new Uint8Array(await res.arrayBuffer()));
        },
    });
};

// THE DOCK'S THREE QUESTIONS OF AN ENROLLMENT (host/enroll.ts), each with one port for its answer. Taken under the
// conditions of the listener above, and from nobody else: this frame's parent, which is the top window, at the dock's
// own origin on this network. Each is answered once on its port, and the port is closed: what could not be answered
// is answered with nothing in it, which its asker reads as "could not be asked".
const ENROLL_ASKS: ReadonlySet<unknown> = new Set(["dock/sign-up-app", "dock/enroll-begin", "dock/enrollment"]);
window.addEventListener("message", (event) => {
    if (!ENROLL_ASKS.has(event.data?.type) || window.parent !== window.top || !accepted(event) || event.origin !== originOfApp(DOCK_APP) || event.ports.length !== 1) return;
    const [port] = event.ports;
    void enrollAnswer(event.data)
        .then(
            (answer) => port.postMessage(answer),
            () => port.postMessage({}),
        )
        .finally(() => port.close());
});

window.addEventListener("message", (event) => {
    // (The page library's requests, the dock's three on the list of outside hosts, host/outside-dock.ts, its four
    // on the background switches, host/background-dock.ts, its five on who may read the log, host/signed-dock.ts,
    // and its word to erase what this browser kept, host/erase-dock.ts.)
    if (!isClientPluginRequest(event.data) && !isDockOutsideRequest(event.data) && !isDockBackgroundRequest(event.data) && !isDockSignedRequest(event.data) && !isDockEraseRequest(event.data)) return;
    if (!accepted(event)) {
        console.error("client host: a message from a window that is not this frame's page was refused");
        return;
    }
    host.handle(event);
});

// THE ONE MESSAGE TAKEN FROM ANOTHER WINDOW THAN THIS FRAME'S PAGE: the
// supervisor's switching page, open in a window of its own, says the app
// was just entered as another account (entered-message.ts, which says why
// that source may be taken and that it is this one type only). A statement
// that comes with it goes to the vault's frame beside this one, which
// alone decides whether to believe it; then this frame's pages have their
// session read again.
window.addEventListener("message", (event) => {
    const told = enteredMessage(event, host.serves);
    if (!told) return;
    void (async () => {
        const believed = told.statement ? await handToVault(told.app, told.statement).catch(() => false) : false;
        const followed = await host.reread(told.app).catch(() => false);
        answerEntered(event, told.id, { believed, followed });
    })();
});

// The page waits for this before it opens its channel. It says nothing but
// that this is the host-only frame and which messages it speaks.
// `answers`: what this frame answers besides protocol 1's requests (a page asks only for what is named), and, after
// those, the word that only the dock sends (host/erase-dock.ts `helloAnswers`: the dock sends it only to a frame that
// named it, and waits on no other).
if (window.parent !== window) window.parent.postMessage({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: helloAnswers() }, "*");
