// The supervisor frame's side of the host of client plugins: it answers the
// pages' CLIENT_PLUGIN_REQUESTs (common-lib's client-plugin.ts) and gives
// the host (host.ts) the things only a document of the supervisor's origin
// has: who is signed in at an app and their token, the legacy key store
// that signs a transaction, the node's address.
//
// RULES
//   - The app is read from the ORIGIN of the window that posted, never from
//     a message. A page reaches its own app's client plugin and no other.
//   - Answers are posted to that window with that origin as the target.
//   - No token, no key and no other app's data is ever posted to a page.
//   - ONE USER PER HOST: an app entered as another account is another host
//     (and so another start of every plugin, with nothing carried over).
//
// WHO IS SIGNED IN
//   The account an app is entered as is what the legacy key store says
//   (`logged_in_user`[app], read directly: ./session-reader.ts): it is the
//   record signing and the token go by, so the host, the page's account
//   menu and the legacy supervisor show the same account. Where that
//   record cannot be read (WebKit without the key's cookie, a store of another form) it is the
//   public device state the sign-in pages keep (`accountFor`,
//   sign-in/device.ts), as before. Where both can be read and differ, the
//   sealed record is the answer, the difference is logged once (the app,
//   not the accounts) and nothing is repaired (./entered-as.ts). Neither
//   loads a legacy plugin. The
//   frame hears of a change by the `storage` event of either (the writers
//   are the sign-in pages and the legacy frame, other documents than this
//   one) and enters its page again as who it now is.
//   ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) localStorage is per
//   TOP-LEVEL origin: both records are then only what was written under pages
//   of this same app, and a `storage` event never crosses from another app's
//   page or from the sign-in pages (top-level pages of this origin): what
//   says that the user signed out elsewhere is the node refusing the token,
//   or a read at use. The user's query
//   token is kept by the legacy plugin `host:auth`, sealed in its store,
//   and it is READ FROM THERE each time a host starts
//   (`Supervisor.hostIdentity`): the host keeps no token at rest, in any
//   form. It holds it in memory, sends it to the node, and gives it to no
//   page and no plugin. (An earlier form kept it in localStorage under
//   `HOST_IDENTITY_KEY`; that item is removed when this file loads.)
//
// SIGNING stays where it is: the user's keys are in the legacy key store
// behind `transact`, and a client plugin's transaction is handed to it
// (`legacy.submit`). The host never sees a key. (The design's vault, its
// own origin running vault.wasm, replaces this; it is not built.)
import { type WireAction, actionsOf, isAccount, saidOf, whyNotCounted, whyNotTheDocks } from "./roles-wire";
import {
    CLIENT_PLUGIN_MESSAGE,
    type ClientPluginRequest,
    isClientPluginRequest,
} from "@psibase/common-lib/messaging";
import { transferOfBeside } from "./beside";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { noteAsked } from "../asked-list";
import { loadGuestSession } from "../guest-session";
import { forgetAskerLeft } from "../left-list";
import { accountFor, signedOutHere } from "../sign-in/device";
import { takenUp } from "../signed-mark";
import type { Checked, ConsentStores, HostTransaction } from "./consent";
import { askerEntered, enteredAs, takeUpFor } from "./entered-as";
import { failure } from "./failure";
import { accountsOf } from "./accounts-of";
import { refusedAs } from "./call-as";
import { blockNumber } from "./floor";
import { freshFloor, recordFloor } from "./floor-record";
import { type App, DOCK_APP, appOf, serviceFromOrigin, underDock } from "./origin";
import { SESSION_ENDED, hostNumber, hostNumberOf, saysSessionEnded, tellSessionEnded } from "./host-number";
import { hostSet, onePageEach } from "./host-set";
import { NOT_SHARED, afterFailure, hostWay, madeHere, sharesHost } from "./one-host";
import { type Acting, type NotConfirmed, actingOf, hostKey, readOf, stackVerdict, toldAs } from "./acting";
import { markOf, viewOf } from "./shell";
import { ticketOfChannel } from "../../../../../shared-ui/lib/show-record.ts";
import { NOT_THAT_APPS, type VaultSaid, sealAnswer, sealWhose } from "./seal";
import { askTicket, ticketWhose } from "./intro-ticket";
import { type KeyRow, type PressedRow, keyRowsFailed, rootsWhose } from "./publish-roots";
import { type SessionRead, readSession } from "./session-reader";
import { browserEnv } from "./token-reader";
import workerUrl from "./worker.ts?worker&url";
import type { Channel, Payload, SubmitRequest } from "./host";
import { APP_PLACEHOLDER, type FromHost, type HostLike, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";
import { HOST_IDENTITY_KEY, eraseHostKept } from "./storage-keys";
import { type DockEraseRequest, dockEraseMessage, dockErasing, isDockEraseRequest } from "./erase-dock";
import { type OutsideDoor, outsideDoor } from "./outside-client";
import type { AppKeyDoor } from "./app-keys";
import { type DockOutsideRequest, dockOutside, dockOutsideMessage, isDockOutsideRequest, showsApp } from "./outside-dock";
import { type AskEnd, asksPerson, signedAsks } from "./signed-ask";
import { type DockSignedAnswer, type DockSignedRequest, dockSignedMessage, dockSigneds, isDockSignedRequest } from "./signed-dock";
import { type SignedWhose, readSigned, signedWhose } from "./signed-reader";
import { idbOutside } from "./outside-store";
import { notInBackground, notTold } from "./background";
import { type DockBackgroundRequest, dockBackgroundMessage, dockBackgrounds, hearsActed, isDockBackgroundRequest, isDockTop } from "./background-dock";
import { type BackgroundStore, idbBackground } from "./background-store";

/** What the legacy supervisor does for the host. */
/** The token of an identity the key store gave, only if it is `user`'s: never another account's for this user's work. */
export const tokenFor = (identity: { user: string | undefined; token: string | undefined }, user: string): string | undefined =>
    identity.user === user ? identity.token : undefined;

export type Legacy = {
    /**
     * Who `origin`'s app is entered as, and their token for it. `user` is
     * who the host that asks was started for: an implementation that reads
     * the store directly looks for that user's token and no other.
     */
    identity(origin: string, user: string): Promise<{ user: string | undefined; token: string | undefined }>;
    /**
     * One transaction of these actions as `user`, signed by the key store;
     * resolves when the node has it in a block. With the broker's words on
     * it (`under`, `confirm`): whoever signs makes THE CHECK
     * (consent.ts) itself, on what it is about to sign.
     */
    /** Resolves when applied, with the block the transaction is in (0: the node did not say) and the block the session then reads from. */
    /** `answers`: what each action of THAT transaction answered in the block, in its order, where the node's reply said (./answers.ts); absent: not said, or what went out was not this transaction. */
    /** `told`: the role account the plugin that made the transaction was told it runs as; absent: none; null: the app is the auth service of an account on the stack (it acts for the person). */
    /** `checked`: THE DOOR'S ANSWER for this transaction, as this frame's own check just gave it. What a role's send hands the dock is held to it (./roles-handed.ts). */
    /** `id`: the transaction's id (32 bytes) where whoever signed made the transaction itself and says it; absent: not said (the legacy plugin's road; a send that went to the dock in a role). */
    submit(origin: string, user: string, transaction: HostTransaction, told?: string | null, checked?: Checked): Promise<{ block: number; floor: number; answers?: Uint8Array[]; id?: Uint8Array }>;
    /** Takes up, for `origin`'s app, a sign-in that this frame's own storage does not record yet (see `seeded`). Optional. */
    /** `again`: although it was taken up for this origin before (the app has just been entered as another account: `reread`). */
    /** `behind`: the key store's record of who the app is entered as is behind the sign-in pages' (./entered-as.ts `behind`). */
    seed?(origin: string, again?: boolean, behind?: boolean): Promise<void>;
    /**
     * Where this frame's storage is kept apart from the sign-in pages'
     * (Safari): what the vault's frame beside it answers to `ks/held` for
     * `app`, as it came. Undefined where this frame is not kept apart, or
     * the vault's frame did not answer (./accounts-of.ts). Optional.
     */
    held?(app: string): Promise<unknown>;
    /**
     * The app of `origin` is logged out, here and now, on its own page's
     * asking (./sign-out.ts): true once done. Optional: where there is
     * none the page is told it was not done, and visits the sign-in page.
     */
    signOut?(origin: string): Promise<boolean>;
    /**
     * THE VAULT'S FRAME, asked to seal or open `app`'s data of `account` (./seal.ts, which decided both): its answer
     * as it came. Asked as Supervisor's own `host`. Optional: where there is none the page is told `unavailable`.
     */
    seal?(op: "ks/seal" | "ks/open", account: string, app: string, name: string, data: string): Promise<VaultSaid>;
    /** THE VAULT'S FRAME, asked to use `account`'s key in an app for that app's plugin (./app-keys.ts, which decided the app). Optional: where there is none the plugin is told the vault could not be asked. */
    appKeys?: AppKeyDoor;
    /**
     * `account`'s own preferences as its files keep them (the dock's sealed file, opened by the vault's frame), for
     * a page at its own address (./user-preferences.ts). Undefined: not to be had now. Optional.
     */
    preferences?(account: string, token: () => Promise<string | undefined>): Promise<Record<string, unknown> | undefined>;
    /** A send in a role, unwound by the dock: `wrap` of the auth plugin of `account`, and the sending of what the bottom layer signs (supervisor.ts). Optional. */
    rolesWrap?(origin: string, account: string, parent: string | undefined, actions: WireAction[], said: Uint8Array | undefined): Promise<unknown>;
    rolesSend?(origin: string, person: string, account: string, actions: WireAction[]): Promise<void>;
    /** What an action says, by the plugin of the service that owns it; undefined: it has no line for it. */
    rolesRender?(origin: string, action: WireAction): Promise<{ headline: string; detail: string | null } | undefined>;
    /** Whether `account` keeps an action waiting, by its own auth plugin's `working-on`; undefined: it could not be asked. */
    rolesWorking?(origin: string, account: string, action: WireAction): Promise<{ service: string; state: string; headline: string; link: string | null } | undefined>;
    /** The level `person` has in `account`, by that account's own auth plugin, asked now (./acting.ts `mayBeTold`). */
    rolesLevel?(origin: string, account: string, person: string, atLeast?: number): Promise<{ service: string; level: string | undefined } | undefined>;
    /** The auth service of an account, as the chain says it now. */
    rolesAuthOf?(origin: string, account: string): Promise<string | undefined>;
    /**
     * A page at its own address (not under the dock) is `account`'s from now: where this device
     * keeps nothing of the account's preferences the frame's own page learns them (host-entry.ts), so that every
     * page of the network is drawn right from its first frame, WHATEVER LIBRARY THE APP WAS BUILT WITH. Optional.
     */
    learn?(account: string, token: () => Promise<string | undefined>): void;
    /**
     * `account`'s OWN published keys, an app each (./publish-roots.ts `keyRowsAsked`); with `row` and THE PERSON'S
     * PRESS in the dock's panel, what that row's button said is done first, while the row is as the press says it
     * showed (`row.shown`). Called for the dock's `key-rows` request and for nothing else. Optional.
     */
    keyRows?(account: string, token: () => Promise<string | undefined>, row: PressedRow | undefined, press: boolean, marked: boolean): Promise<KeyRow[]>;
};

type Page = {
    key: string;
    channel: Channel;
    /**
     * The app of the page's ORIGIN: whose session the page has. It is the
     * channel's app for every page but the dock's, whose channels are each
     * the view of an app it names (./shell.ts) while its session stays its
     * own.
     */
    sessionApp: string;
    origin: string;
    window: Window;
    host: HostLike | undefined;
    /** Whom `host` runs as ("": nobody); undefined while there is no host. */
    user: string | undefined;
    /** While a role is in use (./acting.ts): the account this page and its plugin are told, where it is not `user`. */
    told?: string;
    closed: boolean;
    /**
     * What the store said of this page's app when the frame last read it
     * (undefined: it could not be read). Kept ONLY to tell whether a
     * `storage` event changed anything; no answer is ever given from it.
     */
    seen: string | undefined;
    /** Changes of the store are taken one at a time for a page. */
    changing: Promise<void>;
    /**
     * Only on a channel that shows a stored action: IT WAS TOLD THAT ITS SESSION ENDED. Set at its door as that state
     * passes, whoever sent it (`showDoor`), and nowhere else: from then on nothing is posted to it but the answer to an
     * ask, and what it asks of a host is answered so by this frame, which asks no host (`shows`).
     */
    over?: true;
};

/** What a host answers an ask with, by the payload's kind: a call's reply, the end of a live query, the network's name. */
const ANSWERS: ReadonlySet<Payload["kind"]> = new Set(["reply", "live-end", "network-name"]);
/**
 * THE DOOR OF A CHANNEL THAT SHOWS ONE STORED ACTION: its `send`. Everything its host, the shared host's side
 * (remote.ts) and this frame's own tellers send on such a channel passes here on its way to the frame's window (`post`).
 * ONCE THE STATE THAT SAYS ITS SESSION ENDED HAS PASSED (./host-number.ts `saysSessionEnded`), THE CHANNEL IS OVER
 * (`Page.over`) AND NOTHING MORE THAT IS SENT ON IT IS POSTED BUT THE ANSWER TO AN ASK (`ANSWERS`). WHAT BECOMES OF AN
 * ASK THAT WAS ON ITS WAY TO A HOST WHEN THE STATE PASSED DEPENDS ON WHO TOLD THE CHANNEL:
 *   - ITS HOST, which refused it at attach (host.ts `attach`): that host refuses the ask as well.
 *   - THE SHARED HOST'S SIDE, as a host is made again (remote.ts `start`): the host made now refuses the ask, or
 *     that side answers or holds it where that host cannot be made, as said there. THE NETWORK'S NAME CAN STILL BE
 *     ANSWERED WITH THE NAME on this road: a host that had the node asked for it sends what the node answers,
 *     whatever ended meanwhile (host.ts `networkName`), and the door looks at an answer's kind, not at what it says.
 *   - THIS FRAME, because another account is in front (`changed`): the channel has left its host before it is told.
 *     That host lets go of the channel's calls and live queries with no answer (host.ts `detach`), and the frame's
 *     link has forgotten the channel and hands on nothing that still comes for it (remote.ts `remoteHost`). THE ASK
 *     IS ANSWERED BY NOBODY, the network's name neither. (A document that uses the page library has what waits
 *     ended there by the library, at a state of another session or another user than it was told before:
 *     common-lib client-plugin.ts.)
 * Everything else is dropped, whatever its kind and whoever sends it: that state a second time, `signed-out` when
 * the session is over, an item of a live query, and any kind this list does not name. So "told once, and nothing
 * after" is held here for all that is SENT on the channel, and no teller keeps a list of its own.
 * WHAT THIS FRAME ANSWERS AN ASK WITH ITSELF DOES NOT PASS HERE: it goes by that request's own `post` (`shows`: the
 * refusals of `seal`, `unseal` and `signed`, which the list does not name; `overSays`; `asksHost`'s own refusals).
 * Each is the answer to an ask, so for those the rule is kept by what `shows` posts, not by this door.
 */
const showDoor = (page: Page, post: (payload: Payload) => void) => (payload: Payload) => {
    if (page.over && !ANSWERS.has(payload.kind)) return;
    if (saysSessionEnded(payload)) page.over = true;
    post(payload);
};

/**
 * A CHANNEL THAT IS NOT ONE OF A FRAME THAT SHOWS A STORED ACTION: a page's, or one of the dock's own (`dock`,
 * `dock/<app>`). The page's table of `handle` is served on these and no other, and what decides for a page (`onlyReads`,
 * ./seal.ts `sealWhose`, ./signed-reader.ts `signedWhose`) takes a channel in this form, so that one with a ticket is
 * not handed to it.
 */
type PageSide = Channel & { ticket?: undefined };
const pageSide = (channel: Channel): channel is PageSide => channel.ticket === undefined;
/** What a channel asks of its host: the tail of the page's table and of the show's (`asksHost`). */
type HostAsk = Extract<ClientPluginRequest, { action: "call" | "live" | "live-stop" | "network-name" }>;

/**
 * WHETHER A CALL OR A LIVE QUERY ONLY READS (host.ts `ClientHost.call`; ../../../DOCK-APPS.md, section 14). DECIDED HERE AND
 * NOWHERE ELSE, where the channel is known: this frame made it, from the origin that posted.
 *   - ON THE DOCK'S OWN CHANNEL TO AN APP'S PLUGIN (`dock/<app>`: the dock's, no page of the app)
 *     the dock's page asks for itself, and the host takes it as that app's own view. THERE A LIVE QUERY
 *     ONLY READS, whatever the message says; and A CALL ONLY READS UNLESS THE DOCK SAYS A PRESS OF THE PERSON IS
 *     BEHIND IT (`intent: true`, which only the dock's carrier's `intent` posts: Home ui/src/carry.ts). Anything
 *     but `true` says nothing. So what forgets the word, or is asked of an app the dock never named in its code
 *     (a badge of every added app), opens nothing: its plugin is refused in the host's words the first time it tries.
 *   - EVERYWHERE ELSE the call is the page's own, as ever, whatever the message says: a page of an app (at its own
 *     address, or carried by the dock) and the dock's own page with its own plugin (`dock/home`: a page of `home`).
 * What comes back is the host's word for the call: `true`, or none.
 * (THE CHANNEL OF A FRAME THAT SHOWS ONE STORED ACTION, host.ts `Channel.ticket`, IS NOT ASKED HERE, and does not
 * compile in: its own table hands the host no word (`shows`), the host enters every call and every live query there
 * under the channel's ticket, and the broker holds those to what a call that shows may do, which is less.)
 */
const onlyReads = (channel: PageSide, request: { action: string }): true | undefined => {
    const docksOwn = channel.shell === DOCK_APP && channel.page !== true;
    if (!docksOwn) return undefined;
    return request.action === "live" || (request as { intent?: unknown }).intent !== true ? true : undefined;
};

/** The device's record of accounts (sign-in/device.ts). */
const DEVICE_RECORD = "psibase.accounts.v1";
/** A sealed record's stored name: lowercase hex of an HMAC-SHA256 (token-reader.ts). */
const SEALED_NAME = /^[0-9a-f]{64}$/;

/**
 * The frame's host of client plugins: `handle` takes each CLIENT_PLUGIN_REQUEST.
 * `chainIdPromise` is the network's chain id, from whoever made this frame
 * (each entry has its own way to it; this file starts no request of its own).
 */
export const createClientPluginHost = (legacy: Legacy, chainIdPromise: Promise<string>) => {
    const pages = new Map<string, Page>();
    /**
     * One host for each (user, told) A PAGE OF THIS FRAME IS ON, and no other (./host-set.ts): a host left by its
     * last page (the account in front changed, or the page closed) is ended here and let go.
     */
    const hosts = hostSet<HostLike, Page>((host) => host.end());
    /**
     * THIS DOCUMENT WAS LEFT ONCE (its own `pagehide`): the page it is in was left for another, and the browser may
     * KEEP it and show it again (Safari does: gofractally/psibase#3205). From then on this frame says no `bye` to a
     * host it lets go (`shared`): the page's library closes its channels as the page is left, and a kept document
     * runs that only when it is shown again, long after its locks were freed. Never unset: a `bye` not said costs
     * nothing but a worker the browser ends later; one said for a document that is kept ends a worker under it.
     */
    let leftOnce = false;
    window.addEventListener("pagehide", () => void (leftOnce = true));
    /** THE ROLE IN USE, as the dock said it on its own channel (`roles-use`); none: undefined. (./acting.ts) */
    let acting: Acting | undefined;

    // Left by an earlier form of this file: a token is not kept at rest.
    try {
        window.localStorage.removeItem(HOST_IDENTITY_KEY);
    } catch {
        /* storage refused: there is nothing to remove then */
    }

    /** Has a client plugin's transaction signed by the key store, for the page at `origin`. */
    const sign = (origin: string, user: string) => async (request: SubmitRequest) => {
        if (!user) throw new Error(failure("not-signed-in", "sign in to do this"));
        // The page the host found to have asked must be a page of THIS
        // frame, which has one page: the one at `origin`.
        if (![...pages.values()].some((p) => p.channel === request.channel && p.origin === origin))
            throw new Error(failure("host", "the page that asked for this is not this frame's"));
        // THE CHECK (consent.ts) once more, where the key is reached: on
        // the transaction's packed bytes, with the page's app read from
        // the origin the browser gave for the page, and this origin's own
        // stores (the key store's record of who is entered where, the
        // host's record of standing permissions in IndexedDB).
        // (The origin's app with its number, made here, where this check reads the origin for itself: ./origin.ts `appOf`.)
        const app = appOf(serviceFromOrigin(origin));
        if (!app) throw new Error(failure("host", "the page that asked is not an app's"));
        // THE PAGE'S APP FOR THE CHECK: the origin's, as the browser gave it. Only for a channel of the
        // dock's (./shell.ts: this frame made that channel so because the ORIGIN was the dock's, and for
        // no other origin) it is the app that channel is the view of, and the origin's app is said
        // beside it (`shell`): the check then holds the session to the origin's app.
        // (Whether the origin's app IS the mark's is a compare of numbers: this reading's with the list's.)
        const shell = request.channel.shell;
        if (shell !== undefined && markOf(shell)?.number !== app.number) throw new Error(failure("host", "the page that asked is not the dock's"));
        const page: App = shell !== undefined ? { name: request.channel.app, number: request.channel.number } : app;
        const transaction: HostTransaction = {
            actions: request.actions,
            confirm: request.confirm,
            under: request.under,
            ...(request.joined?.length ? { joined: request.joined } : {}),
            opener: request.app,
            ...(request.evidence ? { evidence: request.evidence } : {}),
            ...(shell !== undefined ? { view: page.name } : {}),
            ...(request.background ? { background: request.background } : {}),
        };
        // SENT IN THE BACKGROUND (host.ts `inBackground`): nobody asked for it, and it is signed through this page.
        // What only this frame knows of the page is held here: it is a page of the app that this frame made so
        // (never the dock's own channel to an app's plugin), and no role is in use.
        if (request.background) {
            if (request.channel.page !== true) throw new Error(notInBackground(`no page of ${request.channel.app} is open`));
            // AND THE PERSON CAN BE TOLD (../../../BACKGROUND-SEND.md, condition 14): the window that opened this page's
            // channel is THE DOCK'S TOP PAGE, this frame's parent at the top: the window `dock-background-acted` is
            // posted to when the network has answered (`tellActed`), and no other. (That the page is one the dock
            // CARRIES, and not the dock's own, is the check's to say: consent.ts BACKGROUND.)
            const through = [...pages.values()].find((p) => p.channel === request.channel && p.origin === origin);
            if (!through || !isDockTop(dockTop(), origin, through.window)) throw new Error(notInBackground(notTold(request.channel.app)));
            if (acting || [...pages.values()].some((p) => p.channel === request.channel && p.told !== undefined)) throw new Error(notInBackground("nothing is sent in the background while a role is in use"));
        }
        // (Loaded when the first transaction comes: a page that only reads does not pay for it.)
        const { checkSubmit } = await import("./consent");
        // (THE ANSWER IS KEPT: in a role nothing is signed here, and what the dock is handed is held to it.)
        const checked = await checkSubmit(transaction, page, user, await stores(origin, user), shell);
        // (Whether the plugin that made it was told a role account: ./acting.ts `whereItGoes`.)
        // (null: the page's app is the auth service of an account on the stack; it acts for the person, and nobody is asked.)
        const asked = [...pages.values()].find((p) => p.channel === request.channel && p.origin === origin);
        const told = asked?.told ?? (asked && acting && acting.person === user && asked.channel.shell === DOCK_APP && acting.auth.includes(asked.channel.app) ? null : undefined);
        const { block, floor, answers, id } = await legacy.submit(origin, user, transaction, told, checked);
        // The receipt's block is written down for a host that starts in the next moment (this tab
        // reloaded: the host that holds the floor ends with it). A block number and a time, at this
        // origin: no credential, nothing of the page or of the transaction (floor-record.ts).
        recordFloor(storage(), await chainIdPromise, user, { block, floor }, Date.now());
        // The transaction's id is handed on where whoever signed says it, and is not there otherwise; the node said its
        // block, and what the transaction's actions answered in it where its reply did (for the host alone: it hands a
        // plugin its own actions' answers).
        return { id, block, floor, answers };
    };
    /** This origin's localStorage, where there is one. */
    const storage = () => {
        try {
            return window.localStorage;
        } catch {
            return undefined;
        }
    };

    /** The check's stores as a document of this origin has them. */
    const stores = async (origin: string, user: string): Promise<ConsentStores> => {
        const { readVerifiers } = await import("./verifiers");
        const page = serviceFromOrigin(origin);
        /** One GraphQL query of a service, with the user's token; undefined: the node did not answer it. */
        const ask = async (service: string, query: string) => {
            // (Only the token of the user the check is FOR: after a switch the key store answers for the account the
            // app is entered as now, and the earlier user's check must not read with that account's token. `tokenFor`.)
            const token = tokenFor(await legacy.identity(origin, user), user);
            const answer = await fetch(siblingUrl(null, service, "/graphql"), {
                method: "POST",
                headers: { "Content-Type": "application/graphql", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                body: query,
            });
            return answer.ok ? answer.text() : undefined;
        };
        return {
            // Which verify services the page's app may name in evidence: read from the chain again,
            // here where the key is reached, with nothing of the plugin's or of the host's in it.
            verifiers: (app) => readVerifiers(app, ask),
            enteredAs: async (app) => {
                const read = await sessionOf(app);
                if (read.ok) return read.session.user ?? undefined;
                // Where the sealed record cannot be read (WebKit without the key's cookie): the page's own app is asked of the
                // legacy key store; another app's session cannot be established, and is not assumed.
                return app === page ? (await legacy.identity(origin, user)).user : undefined;
            },
            // The vault's frame beside this one, asked again here: nothing of what the host compared is taken over.
            ownKeys: async (u, app) => {
                const door = legacy.appKeys;
                return door && u === user ? (await import("./app-keys")).ownKeysOf((request) => door(u, request), app) : undefined;
            },
            // The person's switch "Background transactions", read here again from this origin's own record.
            background: async (u, app) => u === user && (await backgrounds().get(await chainIdPromise, u, app))?.on === true,
        };
    };
    /** The person's background switches as this document has them (./background-store.ts): one for the frame, so that who watches here hears every write of this origin. */
    let switches: BackgroundStore | undefined;
    const backgrounds = () => (switches ??= idbBackground(window.indexedDB));

    /**
     * This frame's hello: a guest's token is at hand; a user's is read from the key store only if the host asks.
     * `floor`: the block of the user's transaction of a moment ago, if there was one (floor-record.ts): a host
     * that starts now, or is joined now, reads nothing below it.
     */
    const greeting = async (user: string, lock: string, told?: string) => {
        const chain = await chainIdPromise;
        return {
            t: "hello",
            user,
            ...(told ? { told } : {}),
            token: user ? undefined : loadGuestSession()?.token,
            chain,
            siblingTemplate: siblingUrl(null, APP_PLACEHOLDER, "/"),
            lock,
            floor: freshFloor(storage(), chain, user, Date.now()),
        } as const;
    };
    /** The user's token from the key store, if the key store still has this page's app entered as `user`. */
    const tokenOf = (origin: string, user: string) => async () => tokenFor(await legacy.identity(origin, user), user);
    /** Outside requests go through this frame's one child, `/outside.html` (outside-client.ts): made when first needed. */
    let door: OutsideDoor | undefined;
    const outside: OutsideDoor = (request, who) => (door ??= outsideDoor())(request, who);
    const refusedFrame = (reason: string) => console.error(`client host: the host refused this frame: ${reason}`);

    /** A host in this frame: a GUEST's where there is no SharedWorker, or anybody's when asked for (`?host=frame` in tests). The same messages, with both ends here. */
    const local = async (user: string, origin: string, told?: string): Promise<HostLike> => {
        // The host itself (the broker's driver, the socket's codec) is
        // loaded only here: a frame that relays to the worker does not need it.
        const [{ makeDeps }, { ClientHost }] = await Promise.all([import("./deps"), import("./host")]);
        const ports = memoryPorts();
        let letGo: (() => void) | undefined;
        serveHost(
            async (hello, services) =>
                new ClientHost(
                    await makeDeps({
                        user: hello.user,
                        ...(hello.told ? { told: hello.told } : {}),
                        token: services.token,
                        chain: hello.chain,
                        // (As the worker's host has it: ./host-number.ts.)
                        session: hostNumber(),
                        sibling: (app, path) => siblingUrl(null, app, path),
                        submit: services.submit,
                        refused: services.refused,
                        outside: services.outside,
                        appKeys: services.appKeys,
                        log: (line) => console.debug(`client host: ${line}`),
                    }),
                ),
            // This frame is "gone" for its host when it lets the host go (./host-set.ts): the host ends then, with its plugins.
            (_lock, run) => void (letGo = run),
        )(ports.host);
        const host = remoteHost(ports.frame, await greeting(user, "", told), sign(origin, user), tokenOf(origin, user), refusedFrame, outside, legacy.appKeys);
        return {
            ...host,
            end() {
                host.end();
                letGo?.();
            },
        };
    };

    /** PLAN A: the user's one host, in a SharedWorker shared by their tabs. */
    const shared = async (user: string, origin: string, told?: string): Promise<HostLike> => {
        const chain = await chainIdPromise;
        // The worker's script, built as a chunk of its own; its name is
        // what makes it one per user and chain.
        // (A browser that has the worker and will not make one throws HERE: told apart from every other failure, `madeHere`.)
        const worker = madeHere(() => new SharedWorker(workerUrl, { name: `psibase-client-host:${chain}:${hostKey(user, told)}` }));
        // Held for as long as this frame lives: the host learns that it is gone.
        // It is HELD before the host is told its name: a host that asked for
        // it first would be granted it at once and take this frame for gone
        // (its pages would be told their state and then nothing more).
        // It is GIVEN UP when this frame lets the host go (./host-set.ts: no page of it is on that account any more),
        // AFTER THE FRAME SAID SO ITSELF (`bye`): to the host that is this frame gone by its own word, and a host
        // every frame left so ends itself (remote.ts `lastGone`, worker.ts). A lock freed with no word (this document
        // unloaded, or kept by the browser) only makes the host forget the frame.
        const lock = `psibase-client-host-frame:${crypto.randomUUID()}`;
        let giveUp: () => void = () => undefined;
        await new Promise<void>((held) => {
            void navigator.locks.request(lock, () => {
                held();
                return new Promise<void>((given) => (giveUp = given));
            });
        });
        worker.port.start();
        const host = remoteHost(
            {
                post: (message: ToHost) => worker.port.postMessage(message),
                onMessage: (handler) => worker.port.addEventListener("message", (e: MessageEvent<FromHost>) => handler(e.data)),
            },
            await greeting(user, lock, told),
            sign(origin, user),
            tokenOf(origin, user),
            refusedFrame,
            outside,
            legacy.appKeys,
        );
        return {
            ...host,
            end() {
                host.end();
                if (!leftOnce) worker.port.postMessage({ t: "bye" } satisfies ToHost);
                giveUp();
                worker.port.close();
            },
        };
    };

    /** Whether this browser gives a person's tabs one host (./one-host.ts `sharesHost`: the sign-in page asks the same function). */
    const shares = sharesHost();
    /** `?host=frame`: a host in this frame for anybody, the suites' way. */
    const askedInFrame = new URLSearchParams(window.location.search).get("host") === "frame";

    /**
     * A host for (user, told), made: kept by `hosts` for as long as a page of this frame is on it.
     *
     * THE ONE PLACE WHERE A HOST COMES TO ACT FOR ANYBODY: nothing else calls `local` or `shared`, and both roads of
     * a page (its `open`, and a change of who its app is entered as) come here by `enter`. So it is here that AN
     * ACCOUNT IS REFUSED A HOST OF THE TAB'S OWN (./one-host.ts; gofractally/psibase#3352): where this browser has
     * no shared worker, and where it has one and would not make it. What is thrown reaches the page as "the host
     * could not start" with the reason (`couldNotStart`); no host is kept (./host-set.ts), so no plugin is started
     * for the account and none is asked anything. A GUEST's host (`user` "") runs in this frame in both cases, as
     * before: visitors keep reading. `?host=frame` is as it was.
     */
    const makeHost = async (user: string, origin: string, told?: string): Promise<HostLike> => {
        const way = hostWay(user, shares, askedInFrame);
        if (way === "refused") throw new Error(NOT_SHARED);
        if (way === "frame") return local(user, origin, told);
        try {
            return await shared(user, origin, told);
        } catch (e) {
            const refused = afterFailure(user, e);
            if (refused) {
                console.error("client host: the shared host could not start, and an account gets none of the tab's own:", e);
                throw refused;
            }
            console.warn("client host: no shared worker here, the host runs in this frame:", e);
            return local(user, origin, told);
        }
    };

    /**
     * The stored names of the two session records, by app, as the last read
     * computed them: what a `storage` event is matched against. They are the
     * items' own names in localStorage (no secret, they open nothing).
     */
    const sealedNames = new Map<string, { user: string; accounts: string }>();

    /** `app`'s session as the key store has it NOW (session-reader.ts: read-only, fails closed). Never from memory. */
    const sessionOf = async (app: string): Promise<SessionRead> => {
        let read: SessionRead;
        try {
            read = await readSession(app, await chainIdPromise, browserEnv());
        } catch (e) {
            read = { ok: false, why: `unexpected: ${(e as Error)?.message ?? e}` };
        }
        if (read.ok && read.names) sealedNames.set(app, read.names);
        return read;
    };
    const sight = (read: SessionRead) => (read.ok ? JSON.stringify([read.session.user, read.session.accounts]) : undefined);

    /** Who the page's app is entered as: the key store's record, or the device's where that cannot be read. No plugin is loaded to learn it. */
    const who = async (page: Page): Promise<string> => {
        const read = await sessionOf(page.sessionApp);
        page.seen = sight(read);
        return entered(page.sessionApp, read);
    };
    // (The device's record is read beside a readable sealed one only to say, once, that they differ: ./entered-as.ts. Nothing is repaired.)
    const entered = enteredAs(accountFor, (line) => console.debug(`client host: ${line}`));

    // The token is read only if the host asks for it.
    const enter = async (page: Page, user?: string) => {
        const as = user ?? (await who(page));
        // THE DOCK'S OWN PAGE, ENTERED AS AN ACCOUNT: the standing note that the dock was left is dropped (./entered-as.ts
        // `askerEntered`; gofractally/psibase#3405). DIRECTLY AFTER THE READ, with nothing awaited between: a sign-out
        // that runs whole while this page's host starts, below, says the note AFTER this, and it stands.
        forgetAskerLeft(askerEntered(page.sessionApp, page.channel.shell, as));
        // WHILE A ROLE IS IN USE the plugin of an app the dock shows is told the role account (./acting.ts).
        const told = toldAs(acting, as, page.channel);
        if (page.closed) return;
        // (One host for each account the plugins are told: a role's is another start of every plugin than the person's.
        // The page is on it from here, and on no other: the one it was on is let go if no page is left on it.)
        const host = await hosts.enter(hostKey(as, told), page, () => makeHost(as, page.origin, told));
        if (page.closed) return hosts.leave(page);
        page.host = host;
        page.user = as;
        // (Entered as an account: what this document asks a node for proofs of is that account's, from here.)
        if (as) enteredFor(as);
        if (told) page.told = told;
        else delete page.told;
        host.attach(page.channel);
        if (as && page.channel.shell === undefined) legacy.learn?.(as, tokenOf(page.origin, as));
    };
    const couldNotStart = (page: Page) => (e: unknown) =>
        page.channel.send({
            kind: "state",
            state: { status: "stale", reason: `the host could not start: ${(e as Error)?.message ?? e}`, user: "", service: page.channel.app, session: 0 },
        });

    /**
     * Before a page's session is first read: where this frame's storage is kept apart from the
     * sign-in pages' (Safari), the sign-in the vault's page placed for the page's app is taken up
     * (`legacy.seed`: Supervisor `seedFromVault`). Once for an origin; a failure is nobody signed in.
     */
    const seeds = new Map<string, Promise<void>>();
    /** `legacy.seed`, told whether the key store's record is behind the sign-in pages' for the origin's app (./entered-as.ts `takeUpFor`). */
    /** NOT ASKED where this frame is kept apart and nothing is left to take up (./entered-as.ts `nothingLeft`: the key store's record, this frame's note and the vault's frame name one account). */
    const takeUp = (origin: string, again: boolean): Promise<void> =>
        takeUpFor(legacy.seed, origin, again, serviceFromOrigin(origin), accountFor, sessionOf, signedOutHere, legacy.held ? { held: legacy.held, mark: takenUp, dock: () => underDock() } : undefined);
    const seeded = (origin: string): Promise<void> => {
        if (!legacy.seed) return Promise.resolve();
        let seed = seeds.get(origin);
        if (!seed) seeds.set(origin, (seed = takeUp(origin, false)));
        return seed;
    };

    /** What says which window is THE DOCK'S TOP PAGE (./background-dock.ts `isDockTop`): this document's origin, its parent and the top window, as the browser has them now. */
    const dockTop = () => ({ mine: window.origin, frame: { parent: window.parent as unknown, top: window.top as unknown } });
    /** Who the dock is entered as, read now from this origin's records (reached only for the dock's own origin: the sign-in taken up for it, then the record, as `who`). */
    const dockUser = async (origin: string) => {
        await seeded(origin);
        return entered(DOCK_APP, await sessionOf(DOCK_APP));
    };
    /**
     * AN APP SENT A TRANSACTION IN THE BACKGROUND, says the host of the page behind `key` (host.ts `acted`): posted to
     * the window that opened that channel ONLY IF IT MAY HEAR IT (./background-dock.ts `hearsActed`: the dock's top
     * page, entered now as the account that host runs as). Anything else that has a channel here (an app's page at its
     * own address, a page of the dock that is not this frame's parent at the top, the dock entered as another account
     * since) is posted nothing.
     */
    const tellActed = async (key: string, to: Window, origin: string, channel: string, payload: Extract<Payload, { kind: "dock-background-acted" }>) => {
        const page = pages.get(key);
        if (!page || page.closed || page.window !== to || page.origin !== origin) return;
        const as = page.host ? page.user : undefined;
        if (!(await hearsActed({ ...dockTop(), user: dockUser }, { origin, window: to }, as))) return;
        // (The page left, or its host is another account's by now.)
        if (page.closed || page.user !== as) return;
        try {
            to.postMessage({ type: CLIENT_PLUGIN_MESSAGE, channel, payload }, origin);
        } catch {
            /* a window with no origin to post at: it is not told */
        }
    };

    const handle = async (event: MessageEvent<ClientPluginRequest>) => {
        const request = event.data;
        const app = serviceFromOrigin(event.origin);
        const from = event.source as Window | null;
        if (!app || !from) return;
        // A channel belongs to the window and origin that opened it.
        const key = `${event.origin} ${request.channel}`;
        const post = (payload: Payload) => {
            // (Only the dock's top page hears that an app sent a transaction in the background: `tellActed`.)
            if (payload.kind === "dock-background-acted") return void tellActed(key, from, event.origin, request.channel, payload);
            from.postMessage(
                {
                    type: CLIENT_PLUGIN_MESSAGE,
                    channel: request.channel,
                    // WHERE A PAGE GOES NEXT (host.ts `go`): the address is made HERE, from the app's name the host
                    // gave and this network's own scheme and host; the page is handed a whole address of this network.
                    payload: payload.kind === "go" ? { kind: "go", to: `${new URL(siblingUrl(null, payload.app, "/")).origin}${payload.path}` } : payload,
                },
                event.origin,
                // (A live query's answer is bytes: handed over to the page's window, not copied. A reply's byte values as well.)
                payload.kind === "live" ? [payload.answer.buffer as ArrayBuffer] : payload.kind === "reply" && payload.ok ? transferOfBeside(payload.beside) : [],
            );
        };
        if (request.action === "open") {
            if (pages.has(key)) return;
            // NO CHANNEL IS MARKED A TERMINAL'S (./shell.ts): an `open` that says `terminal`, whatever it says and
            // whichever origin posted it, is REFUSED WHOLE. It is not opened without the mark either: a page of the
            // dock that still says it does so for a frame whose page names the app it speaks for, and the channel
            // would then be a page's of that app.
            if ("terminal" in request) {
                console.error(`client host: a page of ${app} opened a channel marked as a terminal's: refused (no channel is marked so)`);
                return;
            }
            // WHICH APP'S VIEW THE CHANNEL IS: the origin's own app; or, for the dock's page ONLY, the app it
            // names (./shell.ts, which says why that one origin may). A request that names a view from any other
            // origin is refused whole: nothing is opened for it.
            // THE ORIGIN'S APP WITH ITS NUMBER, made HERE, where the origin is read (./origin.ts `appOf`), and held by
            // the channel from then on. A first label that is no account's name has no number: no channel is opened
            // for it, so no send can come from it.
            const origin = appOf(app);
            if (!origin) {
                console.error(`client host: a page at ${event.origin} is the page of no account: no channel is opened`);
                return;
            }
            const viewed = viewOf(origin, request.view);
            if (!viewed) {
                console.error(`client host: a page of ${app} named the app it is a view of: refused (only the dock does)`);
                return;
            }
            // THE CHANNEL OF A FRAME THAT SHOWS ONE STORED ACTION (host.ts `Channel.ticket`): one more name of the
            // dock's own, `show/<ticket>`. The dock names a page's channel after the app and the page it carries, so
            // no page the dock carries has such a name; and from any other origin, or where what follows is no
            // ticket's number, a channel named so is REFUSED WHOLE: nothing is opened for it, and no page's channel
            // is opened in its place.
            const ticket = ticketOfChannel(request.channel);
            if (ticket !== undefined && (ticket === null || viewed.shell !== DOCK_APP)) {
                console.error(`client host: a page of ${app} opened a channel named as one that shows a stored action: refused (only the dock names one, by a ticket's number)`);
                return;
            }
            // SUCH A CHANNEL IS HELD TO THE HOST ITS TICKET WAS SAID ON (host.ts `Channel.session`): the dock says that
            // host's number, which the `dock-show` the ticket came in told it. An `open` that says none, or what is no
            // host's number, is REFUSED WHOLE in the same way: a ticket's number alone is every host's.
            const session = ticket != null ? hostNumberOf((request as { session?: unknown }).session) : undefined;
            if (ticket != null && session === undefined) {
                console.error(`client host: a page of ${app} opened a channel that shows a stored action and named no session: refused (the dock says the session its ticket came in)`);
                return;
            }
            // A PAGE OF THE APP (host.ts `Channel.page`): the app's page at its own address; or, under the dock, a
            // page of the app that the dock carries. Not the dock's own channels to apps' plugins (`dock/<app>`: the
            // names the dock gives its own and no page's, outside-dock.ts `showsApp`), and not one that shows a
            // stored action.
            const isPage = viewed.shell === undefined || (viewed.shell === DOCK_APP && request.channel !== "dock" && !request.channel.startsWith("dock/") && ticket == null);
            const page: Page = {
                key,
                channel: {
                    app: viewed.app.name,
                    number: viewed.app.number,
                    ...(viewed.shell ? { shell: viewed.shell } : {}),
                    ...(isPage ? { page: true } : {}),
                    ...(ticket != null ? { ticket, session } : {}),
                    send: post,
                },
                sessionApp: app,
                origin: event.origin,
                window: from,
                host: undefined,
                user: undefined,
                closed: false,
                seen: undefined,
                changing: Promise.resolve(),
            };
            // (What is sent on a channel that shows goes through its door.)
            if (ticket != null) page.channel.send = showDoor(page, post);
            pages.set(key, page);
            entering.set(key, seeded(event.origin).then(() => enter(page)).catch(couldNotStart(page)));
            return;
        }
        const page = pages.get(key);
        if (!page || page.window !== from) return;
        // A CHANNEL THAT SHOWS ONE STORED ACTION IS SERVED BY ITS OWN TABLE (`shows`), AND NOTHING BELOW IS REACHED WITH
        // IT: what the page's table gains is not a show's until it is written into the show's.
        if (!pageSide(page.channel)) return shows(page, key, request, post);
        if (request.action === "close") return closes(page, key);
        if (request.action === "session") {
            // THE FRAME'S OWN ANSWER, read now: only a document of this
            // origin can read the records, and the host (a worker) is not
            // asked. No answer is `unavailable`: the page asks the legacy
            // supervisor. This frame does NOT load the legacy path for it.
            await seeded(event.origin);
            const read = await sessionOf(app);
            if (page.closed) return;
            if (!read.ok) {
                console.debug(`client host: the session is not answered here (${read.why})`);
                return post({ kind: "session", id: request.id, unavailable: true });
            }
            // (In a role the app is told the role account and no other: ./acting.ts.)
            const told = read.session.user ? toldAs(acting, read.session.user, page.channel) : undefined;
            if (told) return post({ kind: "session", id: request.id, user: told, accounts: [told] });
            return post({ kind: "session", id: request.id, user: read.session.user, accounts: read.session.accounts });
        }
        if (request.action === "accounts") {
            // THE FRAME'S OWN ANSWER, read now, for the app of the origin
            // that posted (nothing in the message names one): the accounts
            // that app has been entered as in this browser, from this
            // origin's record or, where this frame is kept apart, from the
            // vault's frame under the same app's pages (./accounts-of.ts).
            // Names only; never the accounts the browser knows.
            await seeded(event.origin);
            const accounts = await accountsOf(app, {
                held: async (of) => legacy.held?.(of),
                session: sessionOf,
            });
            if (page.closed) return;
            return post({ kind: "accounts", id: request.id, accounts });
        }
        if (request.action === "sign-out") {
            // THE APP'S OWN "LOG OUT", for the app of the origin that posted (nothing in the message names one) and
            // for no other: done by this frame (./sign-out.ts), with no visit anywhere. The page is told whether
            // it was done, and goes to its app's first page itself. (This frame's pages are not read again here: the
            // other documents of this origin hear of the change by the store's event, as of any other.)
            const done = legacy.signOut ? await legacy.signOut(event.origin).catch(() => false) : false;
            if (page.closed) return;
            return post({ kind: "sign-out", id: request.id, done });
        }
        if (request.action === "switch-intent") {
            // THE APP'S OWN PAGE IS ABOUT TO SWITCH, for the app of the origin that posted (nothing in the message
            // names one): noted for the switching page, which skips its question only for a switch so noted
            // (../asked-list.ts). Names and a one-use value; nothing is switched here.
            return post({ kind: "switch-intent", id: request.id, noted: noteAsked(app, request.account, request.n) });
        }
        await entering.get(key);
        if (request.action === "proceed") {
            page.host?.proceed(page.channel, request.hop);
            return;
        }
        if (request.action === "undecided") {
            // THE DOCK'S WORD, on a channel this frame made as the dock's (the origin was the dock's): no other page's.
            if (page.channel.shell === DOCK_APP) page.host?.undecided(page.channel, request.app, request.request);
            return;
        }
        if (request.action === "seal" || request.action === "unseal") {
            // THE VAULT SEALS OR OPENS THE APP'S DATA (./seal.ts): whose it is, is decided HERE, from the origin that
            // posted, what this frame made the channel as, and whom its host runs as; nothing in the message names an app.
            const whose = sealWhose(app, page.channel, page.host ? page.user : undefined, request, page.told);
            if (!whose.ok) return post({ kind: "seal", id: request.id, ok: false, code: whose.code, message: whose.message });
            const said = legacy.seal ? await legacy.seal(whose.op, whose.account, whose.app, whose.name, whose.data).catch(() => ({ ok: false, code: "unavailable" })) : { ok: false, code: "unavailable" };
            // (The page left, or its host is another account's by now: what was opened for the one is not handed to the other.)
            if (page.closed || page.user !== whose.account) return;
            return post({ kind: "seal", id: request.id, ...sealAnswer(whose.op, said) });
        }
        if (request.action === "signed") {
            // THE PERSON'S LOG OF WHAT THIS BROWSER SENT (./signed-reader.ts): whose it is, is decided HERE, as for `seal`;
            // and it is read only for an app the person gave leave (./signed-dock.ts). Nothing in the message names an app.
            const whose = signedWhose(app, page.channel, page.host ? page.user : undefined, request, page.told);
            if (!whose.ok) return post({ kind: "signed", id: request.id, ok: false, code: whose.code, message: whose.message });
            let said = await readSigned(whose, signedDeps);
            // NO LEAVE, ON A PAGE THE DOCK CARRIES: the person is asked by the dock where this app never asked, or the
            // page says the request follows their press (./signed-ask.ts). The request waits on the question, and
            // the page is told that it does, so that it does not take the wait for a supervisor that is not there.
            if (!said.ok && said.code === "no-leave" && !page.closed && carriedPage(page)) {
                const end = await askSigned(page, whose, request.ask === true, () => post({ kind: "signed", id: request.id, asking: true }));
                if (end === "allowed") said = await readSigned(whose, signedDeps);
            }
            // (The page left, or its host is another account's by now: one account's log is not handed to the other.)
            if (page.closed || page.user !== whose.account) return;
            return post({ kind: "signed", id: request.id, ...said });
        }
        if (request.action === "intro-ticket") {
            // THE DOCK'S CONNECTION TO THE INTRODUCER (./intro-ticket.ts): a ticket for one socket of the account this
            // channel's host runs as, asked for here with the account's token. To the dock's own channel and no other.
            const whose = ticketWhose(app, page.channel, page.host ? page.user : undefined, request, (to, path) => siblingUrl(null, to, path));
            if (!whose.ok) return post({ kind: "intro-ticket", id: request.id, ok: false, code: whose.code, message: whose.message });
            const ticket = await askTicket(whose.ticket, await tokenOf(page.origin, whose.account)().catch(() => undefined));
            if (page.closed || page.user !== whose.account) return;
            return post(ticket ? { kind: "intro-ticket", id: request.id, ok: true, ticket, socket: whose.socket } : { kind: "intro-ticket", id: request.id, ok: false, code: "unavailable", message: "the node gave no ticket" });
        }
        if (request.action === "key-rows") {
            // THE ACCOUNT'S OWN PUBLISHED KEYS, for the dock's own panel: the rows; and, with the person's press on
            // one of them there, its removal. To the dock's own channel and no other (`rootsWhose`).
            const whose = rootsWhose(app, page.channel, page.host ? page.user : undefined, request);
            if (!whose.ok) return post({ kind: "key-rows", id: request.id, ok: false, code: whose.code, message: whose.message });
            if (!legacy.keyRows) return post({ kind: "key-rows", id: request.id, ok: false, code: "unavailable", message: "this frame does not read published keys" });
            // (The row the request names goes with what it showed when it was pressed: `rootsWhose` reads both.)
            const said = await legacy.keyRows(whose.account, tokenOf(page.origin, whose.account), whose.row, whose.press, request.marked === true).then(
                (rows) => ({ ok: true as const, rows }),
                // (The failure's words, and its code: `changed` where the press was refused because the list changed,
                // `not-known` where a Remove's outcome is not known, `hold-stands` where its hold could not be taken
                // back, `refused-unread` where the node refused a Remove and its row could not then be read. What a
                // failure carries as its cause goes to the console: `keyRowsFailed`.)
                (e: unknown) => ({ ok: false as const, ...keyRowsFailed(e) }),
            );
            if (page.closed || page.user !== whose.account) return;
            return post({ kind: "key-rows", id: request.id, ...said });
        }
        if (request.action === "roles-use") {
            // THE DOCK SAYS WHICH ROLE IS IN USE, or that none is (./acting.ts). On the dock's own channel and no
            // other, for the account it is signed in as. Every page this frame serves then follows: one whose plugin
            // is told another account than before is moved to that account's host (`changed`).
            const user = page.host ? page.user : undefined;
            if (app !== DOCK_APP || page.channel.app !== DOCK_APP || page.channel.shell !== undefined || !user || request.as !== user)
                return post({ kind: "roles", id: request.id, ok: false, code: "refused", message: "only the dock says which role is in use" });
            // WHICH SERVICES ARE A RUNG'S OWN IS READ HERE, FROM THE CHAIN, RUNG BY RUNG: the auth service of the
            // person and of each account on the stack, each asked NOW for the level of the one who entered it. The
            // stack is the dock's word; neither the services nor the levels are. (./acting.ts)
            let next: Acting | undefined;
            // (WHY NOT, AS A CODE: "unread" where a read failed, "refused" where what was read does not say the person may. ./acting.ts `stackVerdict`)
            let why: NotConfirmed | undefined;
            if (request.account !== undefined) {
                const stack = Array.isArray(request.stack) && request.stack.length > 0 && request.stack.length <= 8 && request.stack.every((a) => isAccount(a)) ? (request.stack as string[]) : [];
                if (!stack.length || stack[stack.length - 1] !== request.account) why = { code: "refused", message: "not a role the host can read" };
                else {
                    // (`atLeast`: the dock asks BECAUSE OF AN EVENT of that block: each level is read at it or after. ./read-at-least.ts)
                    const atLeast = blockNumber((request as { atLeast?: unknown }).atLeast) || undefined;
                    const [own, ...rungs] = await Promise.all([
                        readOf(legacy.rolesAuthOf?.(page.origin, user) ?? Promise.resolve(undefined)),
                        ...stack.map((account, i) => readOf(legacy.rolesLevel?.(page.origin, account, i ? stack[i - 1] : user, atLeast) ?? Promise.resolve(undefined))),
                    ]);
                    if (page.closed || page.user !== user) return;
                    why = stackVerdict(own, rungs);
                    if (!why && !own.failed) next = actingOf(user, stack, [own.read, ...rungs.map((rung) => (rung.failed ? undefined : rung.read?.service))]);
                    if (!why && !next) why = { code: "refused", message: "not a role the host can read" };
                    // IT COULD NOT BE READ: NOTHING IS CONCLUDED AND NOTHING CHANGES HERE. What was in use stays in use
                    // (a page that is up goes on being told what it was told, never the person in place of a role);
                    // the dock sends nothing meanwhile and asks again.
                    if (why?.code === "unread") return post({ kind: "roles", id: request.id, ok: false, code: why.code, message: why.message });
                }
            }
            // (Refused: no role is in use here, whatever was before.)
            acting = next;
            await Promise.all([...pages.values()].filter((p) => p !== page && !p.closed).map((p) => (p.changing = p.changing.then(() => changed(p)).catch(() => undefined))));
            if (page.closed || page.user !== user) return;
            if (why) return post({ kind: "roles", id: request.id, ok: false, code: why.code, message: why.message });
            // (Said back: the services that are a rung's own, so that the dock answers the same for a legacy page.)
            return post({ kind: "roles", id: request.id, ok: true, value: acting ? { account: acting.account, stack: [...acting.stack], auth: [...acting.auth] } : null });
        }
        if (request.action === "roles-wrap" || request.action === "roles-send" || request.action === "roles-render" || request.action === "roles-working") {
            // A SEND IN A ROLE, UNWOUND BY THE DOCK (./roles-wire.ts): the `wrap` of an account's own auth plugin, and
            // the sending of what the bottom layer signs. TO THE DOCK'S OWN CHANNEL AND NO OTHER, for the account it
            // is signed in as.
            const fail = (message: string) => post({ kind: "roles", id: request.id, ok: false, message: message.slice(0, 300) });
            const user = page.host ? page.user : undefined;
            // (WHO MAY ASK, for all four: ./roles-wire.ts `whyNotTheDocks`.)
            const notTheDocks = whyNotTheDocks(DOCK_APP, { app, channel: page.channel, user }, request.as);
            if (notTheDocks || !user) return fail(notTheDocks ?? "this page is not signed in as that account");
            const actions = actionsOf(request.actions);
            if (!isAccount(request.account) || !actions) return fail("not a send the host can read");
            const account = request.account;
            // (`roles-render`: one action, described by the plugin of the service that owns it, for a layer's ask page.)
            // (`roles-working`: one action, asked of the auth plugin of `account`, after a send: does it keep it waiting.)
            const miscounted = whyNotCounted(request.action, actions.length);
            if (miscounted) return fail(miscounted);
            const doing =
                request.action === "roles-wrap"
                    ? legacy.rolesWrap?.(page.origin, account, isAccount(request.parent) ? request.parent : undefined, actions, saidOf(request.said))
                    : request.action === "roles-render"
                      ? legacy.rolesRender?.(page.origin, actions[0]).then((said) => said ?? null)
                      : request.action === "roles-working"
                        ? legacy.rolesWorking?.(page.origin, account, actions[0]).then((said) => said ?? null)
                      : legacy.rolesSend?.(page.origin, user, account, actions).then(() => true);
            if (!doing) return fail("this frame does not unwind sends");
            const said = await doing.then(
                (value) => ({ ok: true as const, value }),
                (e: unknown) => ({ ok: false as const, message: String((e as Error)?.message ?? e).slice(0, 300) }),
            );
            if (page.closed || page.user !== user) return;
            return post({ kind: "roles", id: request.id, ...said });
        }
        if (request.action === "user-preferences") {
            // THE SIGNED-IN ACCOUNT'S PREFERENCES, for the page's first picture on a device the dock never said them to
            // (common-lib preferences.ts). Only what every page is told anyway (the dock's hello says the same), and
            // only of the account this page's host runs as. Not on a channel the dock opened as an app's view.
            const user = page.host && page.channel.shell === undefined ? page.user : undefined;
            const found = user && legacy.preferences ? await legacy.preferences(user, tokenOf(page.origin, user)).catch(() => undefined) : undefined;
            if (page.closed || page.user !== user) return;
            return post(found ? { kind: "user-preferences", id: request.id, ok: true, preferences: found } : { kind: "user-preferences", id: request.id, ok: false });
        }
        // WHAT IS LEFT IS ASKED OF THE HOST. WHETHER A CALL OR A LIVE QUERY ONLY READS is said here, where the channel is
        // known (`onlyReads`: on the dock's own channel to an app's plugin a live query only reads, whatever the message says).
        asksHost(page, request, post, onlyReads(page.channel, request));
    };
    const entering = new Map<string, Promise<unknown>>();

    /** A channel's page closes it: it is forgotten here, a question that was up for it is over, and its host is told. */
    const closes = (page: Page, key: string) => {
        page.closed = true;
        pages.delete(key);
        entering.delete(key);
        asks.closed(key);
        page.host?.detach(page.channel);
        hosts.leave(page);
    };

    /**
     * WHAT A CHANNEL ASKS OF ITS HOST, for a page's channel and for one that shows: a live query and its stop, the
     * network's name, and a call. `reads`: this frame's word that a call or a live query only reads (`onlyReads`); a
     * channel that shows is handed none.
     */
    const asksHost = (page: Page, request: HostAsk, post: (payload: Payload) => void, reads?: true) => {
        if (request.action === "live") {
            // A LIVE QUERY ON THE CHANNEL'S APP'S PLUGIN: which app is this frame's word (the channel it made from the
            // origin that posted), as for a call; the message names none. The query is bytes, passed as they are.
            if (page.host) page.host.live(page.channel, request.id, request.query, reads);
            else post({ kind: "live-end", id: request.id, message: "the host could not start" });
            return;
        }
        if (request.action === "live-stop") return void page.host?.liveStop(page.channel, request.id);
        if (request.action === "network-name") {
            if (page.host) page.host.networkName(page.channel, request.id);
            else post({ kind: "network-name", id: request.id, ok: false, message: "the host could not start" });
            return;
        }
        // A call made AS a named account: by that account's host, or not at all (call-as.ts).
        const refused = page.host && page.user !== undefined ? refusedAs(request.as, page.told ?? page.user) : undefined;
        if (refused !== undefined)
            post({ kind: "reply", id: request.id, ok: false, source: "host", code: "another-account", message: refused });
        // (The call's byte values go on as they came: bytes, beside the JSON.)
        else if (page.host) page.host.call(page.channel, request.id, request.method, request.args, request.beside, reads);
        else
            post({ kind: "reply", id: request.id, ok: false, source: "host", code: "unavailable", message: "the host could not start" });
    };

    /**
     * WHAT A CHANNEL THAT WAS TOLD ITS SESSION ENDED (`Page.over`) IS ANSWERED for what it asks of a host: no host is
     * asked, and it is answered as a host answers what was open when its session ended. A stop is answered nothing.
     */
    const overSays = (request: HostAsk, post: (payload: Payload) => void) => {
        if (request.action === "call") post({ kind: "reply", id: request.id, ok: false, source: "host", code: "session-ended", message: SESSION_ENDED });
        else if (request.action === "live") post({ kind: "live-end", id: request.id, message: SESSION_ENDED });
        else if (request.action === "network-name") post({ kind: "network-name", id: request.id, ok: false, message: SESSION_ENDED });
    };

    /**
     * THE TABLE OF A CHANNEL THAT SHOWS ONE STORED ACTION (host.ts `Channel.ticket`), ALL OF IT. The dock names such a
     * channel for a frame it puts up at another app's asking: it is no page of its app. IT ASKS ITS CLOSE, AND OF ITS
     * HOST A CALL, A LIVE QUERY AND ITS STOP, AND THE NETWORK'S NAME. A call and a live query go on with no word of this
     * frame's: the host enters them under the channel's ticket whatever the message says. NOTHING ELSE IS SERVED ON IT:
     *   - THE VAULT'S DOOR AND THE PERSON'S LOG (`seal`, `unseal`, `signed`) are a page's. Each is answered refused at
     *     once, in its own kind, so that the frame does not wait: the vault is not asked and no row is read, whatever
     *     leave the app holds.
     *   - Everything else (who is signed in, a sign-out, a hop, the dock's own asks) is answered nothing, and the
     *     console says so: who is signed in is the dock's to tell the frame it made.
     */
    const shows = async (page: Page, key: string, request: ClientPluginRequest, post: (payload: Payload) => void) => {
        if (request.action === "close") return closes(page, key);
        if (request.action === "seal" || request.action === "unseal") return post({ kind: "seal", id: request.id, ok: false, code: "refused", message: NOT_THAT_APPS });
        if (request.action === "signed") return post({ kind: "signed", id: request.id, ok: false, code: "refused", message: NOT_THAT_APPS });
        if (request.action === "call" || request.action === "live" || request.action === "live-stop" || request.action === "network-name") {
            await entering.get(key);
            return page.over ? overSays(request, post) : asksHost(page, request, post);
        }
        console.error(`client host: \`${request.action}\` on a channel that shows a stored action of ${page.channel.app}: refused (such a channel asks a call, a live query and the network's name)`);
    };

    /**
     * THE DOCK'S THREE ACTIONS ON THE USER'S LIST OF OUTSIDE HOSTS (./outside-dock.ts; gofractally/psibase#2456):
     * `outside-list`, `outside-add`, `outside-remove`, on a channel named `dock/<app>`, for that app's lines.
     * THE PRESS on the dock's "Allow" IS THE DOCK'S WORD: this frame cannot see a press made in the page above it
     * (a browser passes one up and to same-origin frames, not down to a frame of another origin). That adds no
     * trust the dock does not have: it already starts every app and draws every consent sheet. What this frame
     * CAN see is checked there, with what only this document has: the browser's word for the origin and the
     * window that posted against this frame's own parent and top, who the dock is entered as (read now, from
     * this origin's records; nothing in the message says), the channels the dock carries, and the list itself.
     * Every refusal is answered to the window that posted, at its origin; an answer holds nothing but the lines
     * of the dock's own channel's app, and only when every check passed.
     */
    /** The log of what this browser sent (./signed-rows.ts), loaded when it is first asked for: it reads transactions, and most pages never ask. */
    const signedDeps = {
        chain: () => chainIdPromise,
        store: async () => (await import("./signed-rows")).browserSigned(),
        fold: async () => {
            const rows = await import("./signed-rows");
            return rows.foldNoted({ chain: () => chainIdPromise, store: rows.browserSigned() });
        },
    };
    /**
     * THIS DOCUMENT ASKS A NODE FOR THE PROOFS OF WHAT ITS ACCOUNT SENT (./signed-page.ts), ITSELF: as the account a
     * page of this frame is entered as, with that account's token (`tokenOf`), at the `transact` host's `/tx_proof`.
     * Made ONCE for the document, when a page is first entered as an account (before that nobody is signed in here
     * and nothing could be asked; a guest's document loads none of it), and told of each such entering (`enter`).
     * NO MESSAGE OF A PAGE REACHES IT: a reading of the log (`signed`) starts no pass and names nothing to ask about.
     */
    let proofs: Promise<(account: string) => void> | undefined;
    const enteredFor = (account: string) => {
        proofs ??= (async () => {
            const [made, rows] = await Promise.all([import("./signed-page"), import("./signed-rows")]);
            return made.documentProofs({
                pages: () => pages.values(),
                chain: signedDeps.chain,
                store: rows.browserSigned(),
                token: (origin, user) => tokenOf(origin, user)(),
                url: siblingUrl(null, "transact", "/tx_proof"),
            });
        })();
        void proofs.then((entered) => entered(account));
    };
    /** A page of an app that the dock carries to this frame (not one of the dock's own channels: `dock`, `dock/<app>` and one that shows a stored action). */
    const carriedPage = (page: Page): boolean => {
        const name = page.key.slice(page.origin.length + 1);
        return page.channel.shell === DOCK_APP && name !== "dock" && !name.startsWith("dock/") && page.channel.ticket === undefined;
    };
    /** The questions "may this app read what you sent?" that are up (./signed-ask.ts). `session`: this frame's number. */
    const asks = signedAsks({
        session: Date.now(),
        now: () => Date.now(),
        later: (run, ms) => {
            const timer = setTimeout(run, ms);
            return () => clearTimeout(timer);
        },
    });
    /** The store's changes end the questions they answer: watched from the first question on. */
    let asksWatched = false;
    /**
     * Puts the question for a reading that found no leave, where it is one that is put (`asksPerson`), and waits for
     * its end. Undefined: nothing was asked. `waits` is called when the request starts to wait.
     */
    const askSigned = async (page: Page, whose: Extract<SignedWhose, { ok: true }>, pressed: boolean, waits: () => void): Promise<AskEnd | undefined> => {
        try {
            const [chain, store] = await Promise.all([signedDeps.chain(), signedDeps.store()]);
            if (!asksPerson(await store.reader(chain, whose.account, whose.app), pressed, Date.now())) return undefined;
            if (!asksWatched) {
                asksWatched = true;
                store.watch(() => void asks.changed((account, app) => store.reader(chain, account, app)));
            }
            if (page.closed) return undefined;
            return await asks.ask({ key: page.key, send: page.channel.send }, whose.account, whose.app, waits);
        } catch {
            return undefined;
        }
    };
    /**
     * The dock's five actions on the leave to read the person's log (./signed-dock.ts): given or taken back on an
     * app's own channel `dock/<app>` or on the channel of a page the dock carries, and listed and switched on the
     * dock's own channel `dock`. Checked as the three above are, and answered the same way.
     */
    const dockSignedActions = dockSigneds({
        mine: window.origin,
        frame: { parent: window.parent, top: window.top },
        user: async (origin) => {
            await seeded(origin);
            return entered(DOCK_APP, await sessionOf(DOCK_APP));
        },
        chain: signedDeps.chain,
        store: signedDeps.store,
        shows: (app, origin) =>
            showsApp(
                [...pages.values()].map((p) => ({ origin: p.origin, name: p.key.slice(p.origin.length + 1), app: p.channel.app, shell: p.channel.shell, closed: p.closed })),
                app,
                origin,
            ),
        pageApp: (origin, source, channel) => {
            const page = pages.get(`${origin} ${channel}`);
            return page && page.window === source && !page.closed && carriedPage(page) ? page.channel.app : undefined;
        },
    });
    const dockSignedLeave = async (event: MessageEvent<DockSignedRequest>) => {
        const from = event.source as Window | null;
        const post = (answer: DockSignedAnswer) => {
            try {
                from?.postMessage(dockSignedMessage(event.data.channel, answer), event.origin);
            } catch {
                /* a window with no origin to answer at: it was refused, and is not told */
            }
        };
        post(await dockSignedActions.answer({ origin: event.origin, source: from, data: event.data }, post));
    };

    const dockOutsideList = async (event: MessageEvent<DockOutsideRequest>) => {
        const from = event.source as Window | null;
        const answer = await dockOutside(
            { origin: event.origin, source: from, data: event.data },
            {
                mine: window.origin,
                frame: { parent: window.parent, top: window.top },
                // (Reached only for the dock's own origin: the sign-in taken up for it, then the record, as `who`.)
                user: async () => {
                    await seeded(event.origin);
                    return entered(DOCK_APP, await sessionOf(DOCK_APP));
                },
                chain: () => chainIdPromise,
                store: idbOutside(window.indexedDB),
                shows: (app) =>
                    showsApp(
                        [...pages.values()].map((p) => ({ origin: p.origin, name: p.key.slice(p.origin.length + 1), app: p.channel.app, shell: p.channel.shell, closed: p.closed })),
                        app,
                        event.origin,
                    ),
            },
        );
        try {
            from?.postMessage(dockOutsideMessage(event.data.channel, answer), event.origin);
        } catch {
            /* a window with no origin to answer at (a sandboxed page): it was refused, and is not told */
        }
    };

    /**
     * THE DOCK'S FOUR ACTIONS ON THE PERSON'S BACKGROUND SWITCHES (./background-dock.ts; ../../../BACKGROUND-SEND.md):
     * its answer to an app's question, on the channel of the page that asked; and the list (live), a switch turned,
     * on its own channel. Who sent it is checked there with what only this document has, as for the outside hosts;
     * the answer goes to the host of the page the question was put on, which alone knows whether it is still up.
     */
    const backgroundDock = dockBackgrounds({
        ...dockTop(),
        user: dockUser,
        chain: () => chainIdPromise,
        get store() {
            return backgrounds();
        },
        // (The channel is one THIS window opened from THIS origin, which this frame made as the dock's, a page of an app.)
        answered: (origin, source, channel, ask, answer) => {
            const page = pages.get(`${origin} ${channel}`);
            if (!page || page.closed || page.window !== source || !page.host || page.channel.shell !== DOCK_APP || page.channel.page !== true) return false;
            page.host.backgroundAnswered(page.channel, ask, answer);
            return true;
        },
    });
    const dockBackground = async (event: MessageEvent<DockBackgroundRequest>) => {
        const from = event.source as Window | null;
        const tell = (answer: Parameters<typeof dockBackgroundMessage>[1]) => {
            try {
                from?.postMessage(dockBackgroundMessage(event.data.channel, answer), event.origin);
            } catch {
                /* a window with no origin to answer at: it was refused, and is not told */
            }
        };
        tell(await backgroundDock.answer({ origin: event.origin, source: from, data: event.data }, tell));
    };

    /**
     * "ERASE WHAT THIS BROWSER KEPT", AT THE DOCK'S WORD (./erase-dock.ts; gofractally/psibase#3342): what the person
     * and their apps saved on this device is erased FROM THIS DOCUMENT'S OWN STORAGE, which is the storage every app
     * under the dock reads through this frame. Who sent it is checked there with what only this document has, as for
     * the switches above. The answer is posted when the erasing has ended, and says what it did: nothing here says
     * "erased" before it is, and nothing runs on a clock.
     */
    const eraseDock = dockErasing({ ...dockTop(), erase: () => eraseHostKept() });
    const dockEraseKept = async (event: MessageEvent<DockEraseRequest>) => {
        const from = event.source as Window | null;
        const answer = await eraseDock.answer({ origin: event.origin, source: from, data: event.data });
        try {
            from?.postMessage(dockEraseMessage(event.data.channel, answer), event.origin);
        } catch {
            /* a window with no origin to answer at: it was refused, and is not told */
        }
    };

    // THE STORE CHANGED (a `storage` event: another document of this origin
    // wrote; the writers are the sign-in pages and the legacy frame, never
    // this frame). The page's session is read again, fresh:
    //   - ANOTHER USER than the host the page is attached to: the page is
    //     detached from that host and attached to the new user's (another
    //     shared worker, by name: one host per user stays the rule). The
    //     page is told `starting`, then the new host's state; its
    //     `onSession` fires.
    //   - the same user and another list of accounts (or the store became
    //     readable, or stopped being): `session-changed`, so that the page
    //     asks `session` again.
    //   - nothing of it changed (a record sealed again with the same
    //     content): nothing is said.
    // It acts on what it READS, never on which event came or in which
    // order: the legacy writer changes the two records a step apart, and
    // each event is one more fresh read.
    const changed = async (page: Page) => {
        // (The page is being entered: what it is entered as is compared with what is read now.)
        await entering.get(page.key);
        if (page.closed) return;
        const before = page.seen;
        const host = page.host;
        const now = await who(page);
        if (page.closed || page.host !== host) return;
        const told = toldAs(acting, now, page.channel);
        // (WHERE IT BELONGS ALREADY: only a page that IS on a host, and on the one of the account now in front. A page
        // on no host is one whose host could not be made (`couldNotStart`): it is entered again here, as any page that
        // follows another account, so that a host that can be made by now is made and the page is put on it.)
        if (host && hosts.keyOf(page) === hostKey(now, told)) {
            // (Not on a channel that shows a stored action: it asks no `session`, and is sent nothing it did not ask for.)
            if (page.seen !== before && pageSide(page.channel)) page.channel.send({ kind: "session-changed" });
            return;
        }
        // (Only a host the page is on is told that the page left it.)
        host?.detach(page.channel);
        // (The account in front changed: the page is on no host until it is entered as the new one, and the host of
        // the account before ends if this was its last page.)
        hosts.leave(page);
        page.host = undefined;
        page.user = undefined;
        // A CHANNEL THAT SHOWS A STORED ACTION IS ENTERED ONCE, AT ITS OPEN, AND NEVER HERE. A ticket is good on the host
        // it was said on and on no other (host.ts `attach`), and the host of the account now in front numbers its own.
        // ONE THAT IS ON NO HOST WHEN IT COMES HERE (its host could not start, or it passed here before) left none, and
        // is entered on none either: nothing here asks whether a host that can be made now is the one its ticket was
        // said on. Its session ended: it is told so, and what it asks of a host from here on is answered so (`shows`).
        // ONE THAT WAS TOLD SO BEFORE IS TOLD NOTHING HERE: its door posts that state once (`showDoor`). Where its host
        // or the shared host's side told it, it is still on that host and LEAVES IT HERE ALL THE SAME; where this
        // frame told it, it passed here before and is on none.
        if (!pageSide(page.channel)) return tellSessionEnded(page.channel);
        page.channel.send({
            kind: "state",
            state: { status: "starting", reason: "", user: told ?? now, service: page.channel.app, session: 0 },
        });
        const entered = enter(page, now).catch(couldNotStart(page));
        // A call made meanwhile waits for the new host.
        entering.set(page.key, entered);
        await entered;
    };
    // THE WINDOW CAME TO THE FRONT (this frame's document is visible when the page that holds it is): a person looks
    // at it again. Each host a page of this frame is on is told once (host.ts `pageFront`): where the node had no
    // place for the host's event socket, that is one of the moments at which it is asked again (events.ts). Nothing
    // is said when the window is hidden, and nothing is scheduled.
    // THE ONE NAMED FOR A HOST IS A PAGE, never a channel that shows a stored action: that one is nobody's moment to
    // its host, and named for it the host's pages would have none.
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState !== "visible") return;
        for (const page of onePageEach([...pages.values()].filter((page) => pageSide(page.channel)))) page.host!.pageFront(page.channel);
    });
    window.addEventListener("storage", (event) => {
        if (event.storageArea !== window.localStorage) return;
        for (const page of pages.values()) {
            const names = sealedNames.get(page.sessionApp);
            const mine =
                // Everything was removed, or the device's record changed (the fallback's source).
                event.key === null ||
                event.key === DEVICE_RECORD ||
                // One of this app's two records; while their names are not known (no client key yet), any sealed record.
                (names ? event.key === names.user || event.key === names.accounts : SEALED_NAME.test(event.key));
            if (!mine) continue;
            page.changing = page.changing.then(() => changed(page)).catch(() => undefined);
        }
    });

    /**
     * THE APP HAS JUST BEEN ENTERED AS ANOTHER ACCOUNT, says the
     * supervisor's switching page from a window of its own
     * (../entered-message.ts). Nothing of that is believed: each page of
     * `app` that this frame serves has its session READ again, as on a
     * `storage` event, and follows what is read. Where this frame is kept
     * apart from the sign-in pages (Safari) no such event ever comes, and
     * what is read is first taken up again from the vault's frame beside
     * this one (`legacy.seed`, again). Resolves when every such page has
     * followed; false: this frame serves no page of the app.
     */
    const reread = async (app: string): Promise<boolean> => {
        const mine = [...pages.values()].filter((page) => page.sessionApp === app);
        for (const origin of new Set(mine.map((page) => page.origin))) {
            const again = takeUp(origin, true);
            seeds.set(origin, again);
            await again;
        }
        await Promise.all(mine.map((page) => (page.changing = page.changing.then(() => changed(page)).catch(() => undefined))));
        return mine.length > 0;
    };

    return {
        // (A message is one of the page library's requests, or one of the dock's three on the list of outside
        // hosts, or one of its four on the background switches, or one of its five on who may read the log of what
        // was sent, or its word to erase what this browser kept, or nothing: an action that is none of them is
        // dropped, on every channel.)
        handle: (event: MessageEvent) =>
            void (isClientPluginRequest(event.data)
                ? handle(event)
                : isDockOutsideRequest(event.data)
                  ? dockOutsideList(event)
                  : isDockBackgroundRequest(event.data)
                    ? dockBackground(event)
                    : isDockSignedRequest(event.data)
                      ? dockSignedLeave(event)
                      : isDockEraseRequest(event.data) && dockEraseKept(event)),
        reread,
        /** The apps of the pages this frame serves. */
        serves: () => [...new Set([...pages.values()].map((page) => page.sessionApp))],
        /**
         * This frame's own relay (../own-events.ts) sent the page at `origin` an answer or events of `block`:
         * the floor of that page's view rises to it in its host (floor.ts), so that what the page then reads
         * through its client plugin is asked for at that block. A page with no host yet has no floor to raise.
         */
        sawEvent: (origin: string, block: number) => {
            for (const page of pages.values()) if (page.origin === origin && !page.closed) page.host?.pageSaw(page.channel, block);
        },
    };
};
