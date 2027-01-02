import { entryFloor } from "./host/read-at-least";
import { type WireAction, type WireAnswer, answerOf, whyNotSent, whyNotWrapped, workingOf } from "./host/roles-wire";
import { answeredNo, failedBy, legacySaid, vaultNamed, vaultRefusal } from "./host/acting";
import { ROLES_HOOK, headline as rolesHeadline, sitePath as rolesSitePath } from "./plugin/roles-host";
import {
    type Refusal,
    QualifiedFunctionCallArgs,
    QualifiedPluginId,
    assertTruthy,
    buildFunctionCallResponse,
    siblingUrl,
} from "@psibase/common-lib";
import {
    PluginErrorObject,
    QualifiedDynCallArgs,
    QualifiedResourceCallArgs,
    RedirectErrorObject,
    getResourceCallArgs,
} from "@psibase/common-lib/messaging";
import {
    getCallArgs,
    toString,
} from "@psibase/common-lib/messaging/function-call-request";
import { pluginId } from "@psibase/common-lib/messaging/plugin-id";

import { AppInterface } from "./app-interface";
import type { Checked, HostTransaction, KeyStoreSignature } from "./host/consent";
import type { OwnKeys } from "./host/app-keys";
import type { HttpRequest, HttpResponse } from "./host-interface";
import { CallContext } from "./call-context";
import { getClientKeyBytes } from "./client-key";
import { type OwnEventsIdentity, ownEventsTokenIs } from "./own-events";
import { failureWords, getPushRefusal, getRecoverableError } from "./plugin/errors";
import { PluginLoader } from "./plugin/plugin-loader";
import { Plugins } from "./plugin/plugins";
import { fetchLastUsed } from "./plugin/prefetch";
import { getServiceMap } from "./plugin/service-context";
import { withTransactionLock } from "./transaction-lock";
import {
    idOfPrivate,
    idOfPublic,
    parsePkcs8,
    pemBody,
    publicPem,
    signDigest,
} from "../../../Vault/ui/src/keystore-codec";
import { EITHER_CASE, TextRefusal, bytesExactly, fromWire, isWalletRequest, toWire } from "../../../Vault/ui/src/keystore-wire";
import { holdPluginClock } from "./component-loading/loader";
import { guestBearerFor, requestSignIn } from "./guest-session";
import {
    abandonRoundWrites,
    beginQueryRound,
    beginRoundWrites,
    commitRoundWrites,
    endQueryRounds,
} from "./plugin/plugin-host";
import { noteKeyMissing, noteVaultLocked } from "./vault-locked";
import { aboutTo, progressFor, progressOver, waitingOn } from "./progress";
import { type VaultAnswer, vaultPage, vaultRequest } from "./vault-client";
import { asksVault, placedLast, signed, signedButApart, takenUpKey, vaultSaid } from "./signed-mark";
import { type App, DOCK_APP, SUPERVISOR_APP, appOf, underDock } from "./host/origin";
import { MAY_ONLY_READ, markKeyNeeded, markSent } from "./host/failure";
import { answersOfPushReply } from "./host/answers";
import { HEAD_PATH, type HeadAnswer, NO_HEAD_READ, Signing, askNode, whyNoHead, whyNotForHead, whyTooLate } from "./host/signing-head";
import { type Signer, hostMakes } from "./host/host-makes";
import type { HowSigned } from "./host/how-signed";
import type { Ask, AskPrepared } from "./host/key-ids";
import { type Maker, loadMaker } from "./host/maker";
import { keepSequence, keptSequence, raiseSequence } from "./host/sequence-kept";
import { noteAnswered, noteSending } from "./host/signed-log";
import { type SessionCall, sessionCallOf, sessionSet, writesLineHere } from "./host/session-line";
import { rememberChoice } from "./sign-in/device-store";

const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
/**
 * THE SIGNATURE OF A `ks/sign` ANSWER: exactly 64 bytes, in a new array of this window. Read by what the value is
 * (Vault ui keystore-wire.ts `bytesExactly`), since the answer may have been heard by the page above
 * (vault-client.ts). Text, or bytes of another size, is no signature and is not made one: THROWS what `not` makes of
 * the reader's words (a page and a vault's page of two versions meet so, until both are loaded again).
 */
const signatureOf = (answer: VaultAnswer, not: (why: string) => Error): Uint8Array => {
    try {
        return bytesExactly((answer.value as { signature?: unknown } | null | undefined)?.signature, 64, "the signature");
    } catch (e) {
        throw not((e as Error).message);
    }
};
import {
    OriginationData,
    assert,
    chainIdPromise,
    isEmbedded,
    networkNamePromise,
    serviceFromOrigin,
    setQueryToken,
} from "./utils";

const rootDomain = siblingUrl();

/** Bytes as a plugin hands them over (a byte array; a binary string in older bindings) as a COPY; anything else: none. */
/**
 * The block a push's reply says the transaction is IN: `block.number` of a
 * `PushReply` whose `outcome` is "ok" at the level `block` or `final`
 * (packages/system/Transact/PUSH-LEVELS.md); 0 for any other reply, and for
 * what is not a reply. `body`: the reply's JSON text, or its bytes.
 */
export const blockOfPushReply = (body: unknown): number => {
    try {
        const text = typeof body === "string" ? body : body instanceof Uint8Array ? new TextDecoder().decode(body) : "";
        const reply = JSON.parse(text) as { level?: unknown; outcome?: unknown; block?: { number?: unknown } | null };
        if (reply.outcome !== "ok" || (reply.level !== "block" && reply.level !== "final")) return 0;
        const number = reply.block?.number;
        return typeof number === "number" && Number.isSafeInteger(number) && number > 0 && number <= 0xffffffff ? number : 0;
    } catch {
        return 0;
    }
};

const bytesOf = (val: unknown): Uint8Array =>
    val instanceof Uint8Array ? val.slice() : typeof val === "string" ? Uint8Array.from(val, (c) => c.charCodeAt(0) & 0xff) : new Uint8Array(0);

// System plugins are always loaded, even if they are not used
//   in a given call context.

const systemPlugins: Array<QualifiedPluginId> = [
    pluginId("accounts", "plugin"),
    pluginId("accounts", "query"),
    pluginId("host", "accounts"),
    pluginId("host", "auth"),
    pluginId("host", "login"),
    pluginId("host", "prompt"),
    pluginId("transact", "plugin"),
    pluginId("transact", "admin"),
    pluginId("transact", "query-auth"),
    pluginId("clientdata", "plugin"),
];

// Control-flow signal thrown to unwind out of a plugin call.
//
// It extends Error so that JCO-transpiled glue never intercepts it: JCO's
// getErrorPayload() re-throws Error instances rather than converting them into a
// component Result::Err. The one exception is an Error carrying its own "payload"
// property, so this class must NOT define one.
class PromptSignal extends Error {
    constructor(readonly kind: "prompt" | "embedded-error" | "preload-error") {
        super(`prompt-signal:${kind}`);
        this.name = "PromptSignal";
    }
}

// Thrown out of a plugin call that asked the vault for something it has not
// answered yet. A plugin runs to completion without waiting, and the vault
// is another origin that can only be asked by message, so the call is cut
// off here, the vault is asked, and the call is made again with the answer
// in hand (`lockedEntry`). Like PromptSignal it extends Error and defines
// no "payload", so the transpiled glue passes it through.
/**
 * What a "no key" answer of the vault's frame carries where the frame keeps
 * its storage apart under this app's pages: its REQUEST for the vault's own
 * page to place the account's keys there (Vault ui/src/enter/request.ts).
 * It goes with the visitor to the sign-in page, unread.
 */
const enterRequestOf = (answer: VaultAnswer): string | undefined =>
    answer.detail?.partition === true && typeof answer.detail.request === "string" ? answer.detail.request : undefined;

/** A legacy page's call was stopped where its transaction would leave, because its app is used in a role (`roleCapture`). */
class RoleSignal extends Error {
    constructor() {
        super("the dock sends this for the account you act as");
    }
}
class VaultSignal extends Error {
    constructor(
        readonly key: string,
        readonly service: string,
        readonly account: string,
        readonly request: unknown,
    ) {
        super("vault-signal");
        this.name = "VaultSignal";
    }
}

/** How many separate things one call may ask the vault for. */
const MAX_VAULT_ROUNDS = 16;

/**
 * A signature for a transaction older than this is not used. A transaction
 * is given its expiration when it is made (three seconds from then), and
 * by the time its signature is there the call has asked the network its
 * questions and may have waited for the vault's frame to load: what is
 * left of the three seconds may not be enough to send it. So it is made
 * again with the time as it is then and signed again. Both are quick the
 * second time: the queries are answered from the first run and the frame
 * is there.
 */
const STALE_SIGNATURE_MS = 700;
/** How many times one call's transaction is made again for its age. */
const MAX_REMADE = 2;
// (What the rule above is for now, gofractally/psibase#2512: a page's
// transaction is SEQUENCED, its header has no time in it, and it lives 120
// blocks after its reference block. Made again after a slow signature it is
// the same bytes, and the signature that was just made is used: the vault
// is not asked twice. What still has this computer's clock in it is a login
// (`get-query-token`: three seconds), and a transaction a plugin's hook
// gave another sender, which expires eight seconds after the head block's
// time and does not change when it is made again either.)

/**
 * A SEQUENCED TRANSACTION THAT LOST ITS SEQUENCE (gofractally/psibase#2512).
 * The account's transactions are numbered, and the chain takes one only
 * above the last. Two devices (or two browsers that share no storage) that
 * sign for one account in the same second give the same number; the node
 * takes one and refuses the other. The legacy `transact` plugin, which
 * signed it, knows that the refused one was not applied (it sent those
 * bytes once, and the answer to that push is the refusal), has read the
 * account's last sequence from the chain into its memory, and says so in
 * these words (Transact plugin/admin `sequence_used`).
 *
 * The call is then made again ONCE, from the start, as a new call: its
 * queries are asked again (a new head block), the transaction has the next
 * sequence and is signed again. Nothing of the refused one is sent again.
 * If the second is refused the same way, the person reads the plugin's
 * sentence: "Another transaction of <account> was signed elsewhere a moment
 * ago: try again."
 */
const SIGNED_ELSEWHERE = "was signed elsewhere a moment ago";
export const signedElsewhere = (e: unknown): boolean => getRecoverableError(e)?.message.includes(SIGNED_ELSEWHERE) ?? false;

// The supervisor facilitates all communication
/** The id of a call this frame makes for itself (`seedFromVault`): no page asked, so nothing is posted for it. */
const OWN_CALL = "own-call-";

export class Supervisor implements AppInterface {
    private plugins: Plugins;

    private loader: PluginLoader;

    private context: CallContext | undefined;

    private embedder: string | undefined;

    private inPreload = false;


    parentOrigination: OriginationData | undefined;

    private getCallContext(): CallContext {
        assertTruthy(this.parentOrigination, "Parent origination corrupted");
        assertTruthy(this.parentOrigination.app, "Root app unrecognized");

        if (!this.context) {
            this.context = new CallContext(
                this.embedder,
                this.parentOrigination.app,
            );
        }
        return this.context;
    }

    private setParentOrigination(callerOrigin: string) {
        assert(
            this.parentOrigination === undefined ||
                this.parentOrigination.origin === callerOrigin,
            "Redundant setting parent origination",
        );

        // (The app is the first label of the page's host, for every host: the network's own name gives a page nothing.)
        this.parentOrigination = {
            app: serviceFromOrigin(callerOrigin),
            origin: callerOrigin,
        };
    }

    // This step loads the full plugin tree (downloading + parsing + JCO transpiling)
    //
    // This does not instantiate wasms, with the exception of core system plugin wasms,
    //   which are instantiated as they are required to be executed during the preloading
    //   of all other plugins.
    //
    // The caller should dispose of all instantiated plugins after the entry function
    //  finishes.
    private preload(plugins: QualifiedPluginId[]): Promise<void> {
        return this.doPreload(plugins);
    }

    private async doPreload(plugins: QualifiedPluginId[]) {
        this.inPreload = true;
        try {
            // Everything this app needed last time is asked for now, in one
            // go, so the walk below finds it already here.
            fetchLastUsed(this.parentOrigination?.app ?? "supervisor", getServiceMap);
            await chainIdPromise;

            if (plugins.length === 0) {
                return;
            }

            // Phase 0: Loads systemPlugins, including those needed to get current user (host:accounts) and its token (host:auth)
            this.loader.trackPlugins([...systemPlugins]);
            await this.loader.processPlugins();
            await this.loader.awaitReady();

            // Required to instantiate system plugins to execute the plugin calls below
            await this.plugins.instantiateAll();

            if (isEmbedded) {
                const promptDetails = await this.supervisorCall(
                    getCallArgs(
                        "host",
                        "prompt",
                        "admin",
                        "get-active-prompt",
                        [],
                    ),
                );
                // A page of the supervisor that is not a prompt (the sign-in
                // page) has no active prompt and so no embedder: its calls
                // are the supervisor's own.
                if (promptDetails) {
                    this.embedder = promptDetails.activeApp;
                    delete this.context; // A new one will be created with the embedder
                }
            }

            const queryToken = this.getActiveQueryToken();
            setQueryToken(queryToken);
            // STOPGAP (#2311 phase 4): a sign-out or another account ends
            // the page's event subscription. See own-events.ts.
            ownEventsTokenIs(queryToken);

            // Phase 1: Compile app plugins (NO instantiation yet — Memory deferred).
            // The sync call to getAuthServices below only touches Phase 0 plugins.
            this.loader.trackPlugins([...plugins]);
            await this.loader.processPlugins();
            await this.loader.awaitReady();

            // Phase 2: Load the auth services for all connected accounts.
            // This sync call uses accounts:plugin (Phase 0, already instantiated).
            const auth_services: string[] = this.authServices(queryToken);

            const addtl_plugins: QualifiedPluginId[] = [];
            for (const service of auth_services) {
                if (!service) continue;

                // Current limitation: an auth service plugin must be called "plugin" ("<service>:plugin")
                addtl_plugins.push(pluginId(service, "plugin"));
            }
            this.loader.trackPlugins(addtl_plugins);

            await this.loader.processPlugins();
            await this.loader.awaitReady();
        } finally {
            this.inPreload = false;
        }
    }

    /**
     * THE PREPARATION'S ONE QUESTION (Phase 2): the auth services of the accounts connected on this device, asked of
     * the node through `accounts:plugin`, under the token host:auth keeps for the host the call is made as (`kept`,
     * as `getActiveQueryToken` read it).
     *
     * A KEPT TOKEN THE NODE PASSED OVER IS GIVEN UP HERE, AND THE QUESTION IS ASKED ONCE MORE (gofractally/psibase#3440).
     * ONLY IN A CALL THE SUPERVISOR MAKES AS ITS OWN PAGE (the app is the supervisor's and there is no embedder): the
     * sign-in page's, and the frame's own calls under an app's page: `seedFromVault`'s take-up, `seedFromDock`'s
     * log-in under the dock, and `arrivedAs` in an app's entering page. Never in an app's page's call, never under a
     * prompt's embedder. So the row given up is the supervisor host's, never an app's. ONLY WHERE THE PLUGINS' HOST
     * HEARD, DURING THE QUESTION, the node's sign that the token was passed over on the answer to a request that went
     * out under that very token (plugin/plugin-host.ts `sendRequestNow`; host/passed-over.ts). WHETHER THE QUESTION
     * FAILED OR WAS ANSWERED: where nobody else pays, the node refuses such a request, and the question fails; at a
     * door that answers everybody it serves the request as nobody's, and the question is answered. That answer was
     * made for nobody: it is not used. Nothing else teaches anything: an answer with no sign (a bare 401, a 403, a
     * 5xx) and a request that could not be made are the question's own outcome, as before, and no word of a plugin's
     * is read.
     *
     * THEN: host:login gives the token up (`givenUp`); the token is read anew (none, or one another tab's log-in kept
     * since), so that the loader's downloads and the page's events no longer go under the dead one; and the question
     * is asked ONCE more, with no listener: whatever it answers or throws is the preparation's. With no kept token the
     * request goes out under the page's own session, where it has one. Where host:login could not be asked, the first
     * outcome (the failure, or the answer) is the preparation's and nothing is asked again.
     *
     * THE PLUGINS ARE NOT DISPOSED BETWEEN THE TWO ASKINGS: a request the node refused is an error VALUE that each
     * export on the road returned, not a trap, so the instances are as they were.
     */
    private authServices(kept: string | undefined): string[] {
        const ask = (): string[] => this.supervisorCall(getCallArgs("accounts", "plugin", "admin", "get-auth-services", []));
        const app = this.parentOrigination?.app;
        if (kept === undefined || app !== SUPERVISOR_APP || this.embedder !== undefined) return ask();

        const heard: string[] = [];
        this.tokenPassedOver = (authorization) => void heard.push(authorization);
        let first: { answered: string[] } | { failed: unknown };
        try {
            first = { answered: ask() };
        } catch (failure) {
            first = { failed: failure };
        } finally {
            this.tokenPassedOver = undefined;
        }
        if (!heard.includes(`Bearer ${kept}`) || !this.givenUp(app, kept)) {
            if ("failed" in first) throw first.failed;
            return first.answered;
        }
        const token = this.getActiveQueryToken();
        setQueryToken(token);
        ownEventsTokenIs(token);
        return ask();
    }

    /**
     * host:login is asked to give `token` up at `app` (`forget-passed-over-for`: the row host:auth keeps goes only
     * where it holds that very token; the node is asked nothing, nobody is logged out, no key and no cookie is
     * touched). False: it could not be asked, because an older host:login has no such function or the call failed.
     * What it answered (whether a row went) is not looked at: the token is read anew either way.
     */
    private givenUp(app: string, token: string): boolean {
        if (!this.plugins.find({ service: "host", plugin: "login" })?.exports("admin", "forget-passed-over-for")) return false;
        try {
            this.supervisorCall(getCallArgs("host", "login", "admin", "forget-passed-over-for", [app, token]));
            return true;
        } catch {
            return false;
        }
    }

    private replyToParent(id: string, result: any) {
        if (id.startsWith(OWN_CALL)) {
            // (A call of this frame's own that waits for its answer: `ownCall`.)
            if (this.ownResults.has(id)) this.ownResults.set(id, result);
            return;
        }
        assertTruthy(this.parentOrigination, "Unknown reply target");
        window.parent.postMessage(
            buildFunctionCallResponse(id, result),
            this.parentOrigination.origin,
        );
    }

    private supervisorCall(callArgs: QualifiedFunctionCallArgs): any {
        const context = this.getCallContext();
        context.stack.push("supervisor", "callFunction");

        let ret: any;
        try {
            ret = this.call(callArgs);
        } finally {
            context.stack.pop();
        }

        return ret;
    }

    private supervisorResourceCall(callArgs: QualifiedResourceCallArgs): any {
        const context = this.getCallContext();
        context.stack.push("supervisor", "callResource");
        let ret: any;
        try {
            ret = this.callResource(callArgs);
        } finally {
            context.stack.pop();
        }

        return ret;
    }

    private getActiveQueryToken(): string | undefined {
        assertTruthy(this.parentOrigination, "Parent origination corrupted");
        assertTruthy(this.parentOrigination.app, "Root app unrecognized");

        const user = this.supervisorCall(
            getCallArgs("host", "accounts", "api", "get-current-user", []),
        );

        if (!user) {
            return undefined;
        }

        const token = this.supervisorCall(
            getCallArgs("host", "auth", "api", "get-active-query-token", [
                this.parentOrigination.app,
                user,
            ]),
        );
        return token;
    }

    // Cleanly tear down the supervisor, free any resources, etc.
    private shutdown(): string[] {
        return this.plugins.disposeAll();
    }

    constructor() {
        this.plugins = new Plugins(this);
        // The parser is no longer loaded here: it and the translator are
        // fetched only when a plugin turns up that this device has not
        // prepared before (plugin/prepared-cache.ts).
        this.loader = new PluginLoader(this.plugins);

        // Without this, in some browsers (e.g. chromium), stale supervisor iframes persist
        //  after navigation events. This ensures that after navigations, dev tools look
        //  clean.
        window.addEventListener("pagehide", () => this.shutdown());
    }

    getRootDomain(): string {
        return rootDomain;
    }

    getClientKey(): Uint8Array {
        return getClientKeyBytes();
    }

    // ------------------------------------------------- sends in a role
    //
    // THE DOCK UNWINDS A SEND IN A ROLE (Home; agents/app/notes/roles/auth-plugin-contract.wit). Two things it asks
    // of this frame, and only the dock's own page may (host/frame.ts): the `wrap` of an account's own auth plugin,
    // and the sending of what the bottom layer signs. Both are calls of the legacy kind, made as the dock's page:
    // the plugin sees `home` as its caller, and what is sent is signed as the signed-in person by the path every
    // legacy plugin's transaction takes (start-tx ... finish-tx). host/consent.ts is not part of that path and is
    // not changed.

    /** The answers of calls this frame made for itself and waits for (`ownCall`). */
    private ownResults = new Map<string, any>();
    /** What `rolesSend` is adding to the transaction of the call that is running: each action by its numbers. */
    private rolesSending: { service: bigint; method: bigint; data: Uint8Array }[] | undefined;
    /**
     * THE CALL THAT RUNS IS ONE OF THIS FRAME'S OWN THAT ONLY ASKS A PLUGIN SOMETHING (`ownCall` with nothing to send:
     * the `wrap`, `render`, `working-on` and `level` of the roles hook, and the read of an account's auth service).
     * Every call of the legacy kind runs between `start-tx` and `finish-tx`, and what a plugin adds to the open
     * transaction meanwhile is signed as the signed-in person and pushed: a plugin that is merely asked to describe
     * an action could so send one of its own, with no press of the person's. WHILE THIS IS SET:
     *   - of the transaction plugin NOTHING is reached (`call`): every function of it (an action added, a signature,
     *     evidence, a proposal, a hook on what is sent) is refused before the plugin is called. The token a reader's
     *     queries are made with is the plugin `query-auth`'s, which is not that plugin, and is reached as ever;
     *   - NO TRANSACTION PASSES THE DOOR to the node (`checkOutgoing`), whoever built or signed it.
     * Both in the host's words (host/failure.ts `MAY_ONLY_READ`). What the bottom layer signs (`rolesSend`) and a
     * page's own call (`entry`) never set it. (`sign` is not closed: a reader's token is had by a signature.)
     */
    private ownReads = false;
    /**
     * WHO THE PLUGINS OF THE CALL THAT RUNS ARE TOLD IS SIGNED IN, where that is not the person (a role in use): set
     * for one entry, from the dock's word for the page's app (`entry`) or from what the dock's own call names
     * (`ownCall`). Read in `call`, where a plugin's question to `host:accounts` is answered (host/acting.ts
     * `legacySaid`). Undefined: no role; the accounts plugin answers as ever.
     */
    private legacyTold: { as: string | undefined } | undefined;
    /**
     * THE BLOCK THE QUERIES OF THE CALL THAT RUNS MUST BE OF OR AFTER (host/read-at-least.ts): set for one call of
     * this frame's own that reads BECAUSE OF AN EVENT (`rolesLevel` when an auth service said its members changed),
     * and for a page's call that says its floor (`entry`); the plugins' queries then say it to the node and are not
     * answered from what is remembered of an earlier block. Undefined: as ever.
     */
    readAtLeast: number | undefined;
    /** The timer that says an entry has not finished after a while (`entry`): stopped where the wait is the person's. */
    private slowTimer: number | undefined;
    /**
     * A LEGACY PAGE'S CALL WHILE THE DOCK SAYS ITS APP IS USED IN A ROLE (`entry`; host/roles-submit.ts `roleOfPage`).
     * Set for that one call. The actions its plugins add are noted here as they are added (the service is the
     * plugin's own, from the host's stack); NOTHING IS SIGNED (`sign` asks no vault and answers no signature of
     * anybody's) and NOTHING IS PUSHED (`checkOutgoing` stops the push). The noted actions are then handed to the
     * dock, which unwinds them through the stack, and the page's call is answered by how that ended.
     */
    private roleCapture: { actions: { service: string; method: string; data: string }[]; as: string | undefined; result?: any; stopped?: boolean } | undefined;

    /** A call of the legacy kind made for the dock's page, in its turn, whose answer comes back here. A plugin's error is thrown as an Error with its words. */
    /** Whether the plugin of `service` is loaded and exports `method` of the roles hook: from its own list of exports, nothing is called or loaded. */
    rolesHookExported(service: string, method: string): boolean {
        return this.plugins.find({ service, plugin: "plugin" })?.exports(ROLES_HOOK, method) ?? false;
    }

    /** Set while an own call runs: told by the plugins' host that a request went unanswered by the node. */
    requestUnanswered?: () => void;
    /**
     * Set for the one question of a preparation, in a call the supervisor makes as its own page (`authServices`): told
     * by the plugins' host that the node passed a plugin's own token over, whatever it answered the request
     * (plugin-host.ts `sendRequestNow`), with the `Authorization` the plugin had set.
     */
    tokenPassedOver?: (authorization: string) => void;

    private async ownCall(callerOrigin: string, args: QualifiedFunctionCallArgs, sending?: { service: bigint; method: bigint; data: Uint8Array }[], told?: string, atLeast?: number): Promise<any> {
        const id = `${OWN_CALL}${window.crypto.randomUUID()}`;
        let unanswered = false;
        const run = async () => {
            this.ownResults.set(id, undefined);
            // (A request this call makes that the node does not answer: plugin-host.ts `sendRequestNow`.)
            this.requestUnanswered = () => void (unanswered = true);
            this.rolesSending = sending;
            // (Nothing to send: the call only asks.)
            this.ownReads = sending === undefined;
            this.legacyTold = told === undefined ? undefined : { as: told };
            this.readAtLeast = atLeast;
            try {
                await this.lockedEntry(callerOrigin, id, args, performance.now());
                return this.ownResults.get(id);
            } finally {
                this.requestUnanswered = undefined;
                this.readAtLeast = undefined;
                this.legacyTold = undefined;
                this.ownReads = false;
                this.rolesSending = undefined;
                this.ownResults.delete(id);
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        const result = await next;
        if (result instanceof Error || (result && typeof result === "object" && typeof result.name === "string" && /ErrorObject$/.test(result.name)))
            // (WITH WHO PRODUCED IT, where a plugin did, and whether the node left a request of the call unanswered: host/acting.ts `answeredNo`)
            throw failedBy(String(result.message ?? result).slice(0, 300), (result as { pluginId?: { service?: unknown } }).pluginId?.service, unanswered);
        return result;
    }

    /**
     * ONE ACTION INTO THE OPEN TRANSACTION, BY ITS TWO NUMBERS: the transaction plugin's entry for the supervisor alone
     * (`supervisor` / `add-action`: the service's number, the method's number, the packed arguments). No name is
     * handed over and no service is pushed on the stack for it: the caller that entry asks for is the supervisor
     * itself (`supervisorCall`), and the plugin turns nothing. The two places that add what this host holds come
     * here: a client plugin's checked transaction (`hostSubmit`) and what the bottom of an unwind signs (`rolesAdd`).
     */
    private addAction(action: { service: bigint; method: bigint; data: Uint8Array }): void {
        this.supervisorCall(getCallArgs("transact", "plugin", "supervisor", "add-action", [action.service, action.method, action.data]));
    }

    private rolesAdd(actions: { service: bigint; method: bigint; data: Uint8Array }[]): undefined {
        for (const action of actions) this.addAction(action);
        return undefined;
    }

    /** The auth service of `account` as the chain names it now (the accounts service's own plugin); undefined: no such account. */
    private async rolesAuthService(callerOrigin: string, account: string, atLeast?: number): Promise<string | undefined> {
        const said = await this.ownCall(callerOrigin, getCallArgs("accounts", "query", "api", "get-account", [account]), undefined, undefined, atLeast);
        const service = said?.authService;
        return typeof service === "string" && service ? service : undefined;
    }

    /**
     * `wrap` OF THE AUTH PLUGIN OF `account`: which plugin that is is read from the chain HERE, so the whole of
     * what the account sends reaches its own auth service's plugin and no other. Answers the service asked and
     * what it said.
     */
    async rolesWrap(callerOrigin: string, account: string, parent: string | undefined, actions: WireAction[], said: Uint8Array | undefined): Promise<{ service: string; answer: WireAnswer }> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock unwinds a send");
        const no = whyNotWrapped(account, actions);
        if (no) throw new Error(`roles: ${no}`);
        const service = await this.rolesAuthService(callerOrigin, account);
        if (!service) throw new Error(`roles: ${account} is no account the chain names`);
        const answer = await this.ownCall(
            callerOrigin,
            getCallArgs(service, "plugin", ROLES_HOOK, "wrap", [account, parent, actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: fromHex(a.data) })), said]),
            undefined,
            // (The layer's own plugin is told the rung below it: `parent`; none: the person, as ever.)
            parent,
        );
        return { service, answer: answerOf(answer) };
    }

    /**
     * WHAT AN ACTION SAYS, in the words of the service that owns it: its own plugin's `render` (roles-hook-auth),
     * for a layer's ask page that asked the dock. Undefined: that service has no such plugin or gave no line, and
     * the page keeps its plain line. The words are cut to a headline and a path of that service's own site.
     */
    async rolesRender(callerOrigin: string, action: WireAction): Promise<{ headline: string; detail: string | null } | undefined> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock unwinds a send");
        try {
            // ASKED ONLY OF A PLUGIN THAT EXPORTS THE HOOK, known from its own list of exports and not by trying: a
            // service whose plugin has none (or has no plugin) is said in the plain line, silently.
            await networkNamePromise;
            const plugin = { service: action.service, plugin: "plugin" };
            // (In the one queue of entries, as every call is: a load never runs beside a call.)
            const look = async () => {
                this.setParentOrigination(callerOrigin);
                await this.preload([plugin]);
                return this.plugins.getPlugin(plugin).plugin.exports(ROLES_HOOK, "render");
            };
            const looked = this.entryQueue.then(look, look);
            this.entryQueue = looked.catch(() => undefined);
            if (!(await looked)) return undefined;
            const said = await this.ownCall(callerOrigin, getCallArgs(action.service, "plugin", ROLES_HOOK, "render", [{ sender: action.sender, service: action.service, method: action.method, rawData: fromHex(action.data) }]), undefined, action.sender);
            const line = rolesHeadline(said?.headline);
            return line ? { headline: line, detail: rolesSitePath(said?.detail) ?? null } : undefined;
        } catch {
            return undefined;
        }
    }

    /**
     * WHETHER `account` KEEPS AN ACTION WAITING, in the word of its own auth service's plugin (`working-on` of
     * roles-hook-auth), for the dock after a send in a role: `none`, the action is not waiting there (it ran, or was
     * never the account's); else it is being decided, was sent later, or was declined. Which plugin is read from the
     * chain HERE. Undefined: IT COULD NOT BE ASKED (no such account, a plugin without the hook, a word that is none
     * of the four, a failure): the dock then concludes nothing from it.
     */
    async rolesWorking(callerOrigin: string, account: string, action: WireAction): Promise<{ service: string; state: string; headline: string; link: string | null } | undefined> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock unwinds a send");
        try {
            const service = await this.rolesAuthService(callerOrigin, account);
            if (!service) return undefined;
            await networkNamePromise;
            const plugin = { service, plugin: "plugin" };
            // (Asked only of a plugin that exports the hook, in the one queue of entries: as `rolesRender`.)
            const look = async () => {
                this.setParentOrigination(callerOrigin);
                await this.preload([plugin]);
                return this.plugins.getPlugin(plugin).plugin.exports(ROLES_HOOK, "working-on");
            };
            const looked = this.entryQueue.then(look, look);
            this.entryQueue = looked.catch(() => undefined);
            if (!(await looked)) return undefined;
            const said = await this.ownCall(callerOrigin, getCallArgs(service, "plugin", ROLES_HOOK, "working-on", [account, { sender: action.sender, service: action.service, method: action.method, rawData: fromHex(action.data) }]));
            return workingOf(service, said, rolesHeadline, rolesSitePath);
        } catch {
            return undefined;
        }
    }

    /** THE LEVEL `person` has in `account`, as the plugin of that account's own auth service says NOW (`level` of roles-hook-auth); undefined: no such account. */
    async rolesLevel(callerOrigin: string, account: string, person: string, atLeast?: number): Promise<{ service: string; level: string | undefined } | undefined> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock says which role is in use");
        const service = await this.rolesAuthService(callerOrigin, account, atLeast);
        if (!service) return undefined;
        // (`atLeast`: asked because of an event; the plugin's read is of that block or after. host/read-at-least.ts)
        try {
            const said: unknown = await this.ownCall(callerOrigin, getCallArgs(service, "plugin", ROLES_HOOK, "level", [account, person]), undefined, undefined, atLeast);
            return { service, level: typeof said === "string" ? said : undefined };
        } catch (failure) {
            // THE CALL FAILED THOUGH THE NODE ANSWERED ALL IT WAS ASKED: the service said no (a query it does not
            // answer for this person). THAT IS READ, and it does not say the person may. host/acting.ts `answeredNo`
            if (answeredNo(failure)) return { service, level: undefined };
            throw failure;
        }
    }

    /** The auth service of `account` as the chain says it now (for the dock's frame: which services are a rung's own). */
    async rolesAuthOf(callerOrigin: string, account: string): Promise<string | undefined> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock says which role is in use");
        return this.rolesAuthService(callerOrigin, account);
    }

    /**
     * WHAT THE BOTTOM LAYER SIGNS IS SENT, as the signed-in person: actions of the auth service of `account` (the
     * layer that answered them), and of no other service (host/roles-wire.ts `whyNotSent`).
     */
    async rolesSend(callerOrigin: string, person: string, account: string, actions: WireAction[]): Promise<void> {
        if (serviceFromOrigin(callerOrigin) !== DOCK_APP) throw new Error("roles: only the dock unwinds a send");
        const no = whyNotSent(person, await this.rolesAuthService(callerOrigin, account), actions);
        if (no) throw new Error(`roles: ${no}`);
        // (THE WIRE'S NAMES BECOME NUMBERS HERE, once: what is added to the transaction is the numbers. host/roles-handed.ts)
        const { sendOfWire } = await import("./host/roles-handed");
        const sent = sendOfWire(actions.map((a) => ({ service: a.service, method: a.method, data: fromHex(a.data) })));
        if ("no" in sent) throw new Error(`roles: ${sent.no}`);
        await this.ownCall(callerOrigin, getCallArgs("transact", "plugin", "supervisor", "add-action", []), sent);
    }

    getServiceStack(): string[] {
        assertTruthy(this.context, "Uninitialized call context");
        return this.context.stack.export();
    }

    // ------------------------------------------------- the key store
    //
    // `host:crypto` keeps no key itself and neither does this origin: the
    // plugins' key store is the vault's (Vault keystore.ts, gofractally/
    // psibase#2334). What follows is `host:crypto`'s way to it.
    //
    // A key a plugin hands in (`import-key`, `import-key-transient`) comes
    // from that plugin, which holds it, and passes through here on its way
    // to the vault. From then on it is kept there and signs there.

    /** Keys handed in for the transaction being made now, by the name of their public key. */
    private transientKeys = new Map<string, string>();
    /** What was sent to the vault's key store and is not yet known to be done. */
    private keyStoreWork = new Map<string, Promise<VaultAnswer>>();

    /**
     * Sends the key store something that needs no answer in the plugin's hand. Once per call for one `key`, which
     * the caller states FROM THE CONTENT: the operation, then the PEM text or the hex of the public key's bytes. (A
     * request that holds bytes has no text of its own by which two of one operation are told apart.)
     */
    private toKeyStore(key: string, request: { op: string } & Record<string, unknown>) {
        if (!this.keyStoreWork.has(key)) this.keyStoreWork.set(key, vaultRequest("host", "host", request));
    }

    /** `import-key`: the key is the vault's to keep from here on. The plugin is told its public key. */
    importKey(privateKey: string): string {
        const key = parsePkcs8(pemBody(privateKey));
        try {
            this.toKeyStore(`ks/import\n${privateKey}`, { op: "ks/import", privateKey });
            return publicPem(key);
        } finally {
            key.secret.fill(0);
        }
    }

    /**
     * `import-key-transient`: a key for the transaction being made now (an
     * invite's, a credential's). It goes to the vault with the request for
     * its signature, signs there, and is kept nowhere; here it is held
     * until the call is over.
     */
    importKeyTransient(privateKey: string): string {
        const key = parsePkcs8(pemBody(privateKey));
        try {
            this.transientKeys.set(idOfPrivate(key), privateKey);
            return publicPem(key);
        } finally {
            key.secret.fill(0);
        }
    }

    deleteKey(publicKey: Uint8Array): void {
        // The message carries the key's BYTES: a copy made now, because it is posted after this call is over and what
        // a plugin hands in is the plugin's own. (The hex is the name of the work in this call, and goes nowhere.)
        this.toKeyStore(`ks/delete\n${toHex(publicKey)}`, { op: "ks/delete", publicKey: new Uint8Array(publicKey) });
    }

    /**
     * `sign-explicit`: the caller passes the private key (PKCS #8 DER) with
     * the digest, and has the signature computed for it. Nothing is kept.
     */
    signExplicit(msg: Uint8Array, privateKey: Uint8Array | string): Uint8Array {
        const key = parsePkcs8(typeof privateKey === "string" ? pemBody(privateKey) : privateKey);
        try {
            return signDigest(key, msg);
        } finally {
            key.secret.fill(0);
        }
    }

    /**
     * `sign`: the vault signs with the key it keeps for the public key (DER
     * SubjectPublicKeyInfo). The vault can only be asked by message, so the
     * call is cut off here, the vault is asked, and the call is made again
     * with the signature there for it (`lockedEntry`), as for `vaultCall`.
     */
    sign(msg: Uint8Array, publicKey: Uint8Array | string): Uint8Array {
        // IN A ROLE NOTHING IS SIGNED HERE: the vault is not asked, and what is handed back is no signature.
        if (this.roleCapture) return new Uint8Array(64);
        const der = typeof publicKey === "string" ? pemBody(publicKey) : publicKey;
        // (The answer is kept under the hex of the digest and of the key: made for this name, and sent nowhere.)
        const key = `host\nks\n${toHex(msg)}\n${toHex(der)}`;
        const answer = this.vaultAnswers.get(key);
        if (!answer) {
            const transient = this.transientKeys.get(idOfPublic(der));
            // THE MESSAGE CARRIES THE DIGEST AND THE KEY AS BYTES: copies made now, because the vault is asked after
            // this call was cut off and what a plugin hands in is the plugin's own.
            throw new VaultSignal(key, "host", "host", { op: "ks/sign", digest: new Uint8Array(msg), publicKey: new Uint8Array(der), ...(transient ? { transient } : {}) });
        }
        if (answer.ok) {
            const signature = signatureOf(answer, (why) => new Error(`The vault's answer was not understood (${why}). Load the page again.`));
            // A CLIENT PLUGIN'S TRANSACTION (hostSubmit): every signature of
            // the legacy path is made here (host:crypto's `sign` is this
            // function), so the frame KNOWS the key the key store signed with
            // and the signature it made. Both are kept (copies) for the door,
            // which requires the leading claim to be that key and the first
            // proof to be that signature (consent.ts `whyNotSigned`). Kept
            // where the signature is HANDED to the plugin: in the round in
            // which the vault is asked nothing is handed over, and the list
            // is emptied where a round begins, so what the door reads is
            // what the round that pushes was given. With no such transaction
            // open (always, for a legacy page) this is one comparison and
            // nothing else. The DIGEST the key store was handed is kept
            // beside them: the vault signs the 32 bytes as they are (it
            // hashes nothing), so they are what the signature is over,
            // and the door holds them to the hash for the head's block
            // (host/signing-head.ts `whyNotForHead`).
            const guard = this.hostTx;
            if (guard) guard.made.push({ key: der.slice(), signature: signature.slice(), digest: msg.slice() });
            return signature;
        }
        if (answer.code === "locked") {
            // The account's vault was locked by its holder (it has no
            // lock by time). The visitor is sent to the vault's
            // page to unlock it and comes back to where they were
            // (sign-in/main.ts reads the note).
            const account = String(answer.detail?.account ?? "");
            noteVaultLocked(account);
            requestSignIn();
            throw new Error(`${account || "The account"}'s vault is locked. Use your passkey to unlock it, then try again.`);
        }
        if (answer.code === "no-key") {
            // The vault keeps no key for the one the account has on the
            // chain: none, or the one from before its signing key was
            // replaced elsewhere. The account's passkey puts that right
            // (logging in makes the vault take the present key), so an
            // app's page is sent to the sign-in page as for a locked
            // vault, with a note of which account (vault-locked.ts). Not
            // when the sign-in page itself is the one calling: it sees
            // this error and asks for the passkey there and then.
            if (this.parentOrigination && this.parentOrigination.origin !== window.origin) {
                const account = String(
                    this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? "",
                );
                noteKeyMissing(account);
                requestSignIn(enterRequestOf(answer));
            }
            throw new Error(
                `No key for this account is kept in this browser (${String(answer.detail?.publicKey ?? "").slice(0, 16)}…). Sign in again.`,
            );
        }
        throw new Error(answer.message ?? "The vault did not sign.");
    }

    /** The vault's answers to what the call in progress has asked so far. */
    private vaultAnswers = new Map<string, VaultAnswer>();

    /**
     * One operation of the vault, for the plugin that is calling
     * (gofractally/psibase#2334). `request` and the answer are JSON.
     *
     * Who is calling is read from the call stack, which only Supervisor
     * writes: the frame below host:vault's own. It is the service whose
     * plugin, or whose page, called host:vault; nothing the caller passes
     * can name another. The account is the one that app is signed in as.
     *
     * THE JSON IS THIS INTERFACE'S, AND TEXT ENDS HERE. A request about the
     * app's own keys (`public-key`, `extended-public`, `sign`) writes its
     * bytes as hex, in either case: they are made bytes before the vault
     * is asked (keystore-wire.ts `toWire`), and the public key and the
     * signatures the vault answers as bytes are made hex before the JSON
     * is written (`fromWire`). Hex that is not a member's is refused here
     * as the vault refuses a request it cannot read, and nothing is
     * asked. Only those three are turned: any other request goes as it
     * came. (The extended key is answered as its standard text.)
     */
    vaultCall(request: string): string {
        assertTruthy(this.context, "Uninitialized call context");
        const service = this.context.stack.peek(1)?.service;
        assertTruthy(service, "The vault was not called by a plugin or a page");
        const signedOut = { ok: false, code: "signed-out", message: "nobody is signed in" };
        const account: string | undefined = this.supervisorCall(
            getCallArgs("host", "accounts", "api", "get-current-user", []),
        );
        if (!account) return JSON.stringify(signedOut);

        // (In a role an app gets nothing of the person's keys: refused here, the vault is not asked. host/acting.ts.)
        const refusal = vaultRefusal(service, (JSON.parse(request) as { op?: unknown }).op, this.legacyTold);
        if (refusal) return JSON.stringify({ ok: false, code: "refused", message: refusal });

        const key = `${service}\n${account}\n${request}`;
        const answer = this.vaultAnswers.get(key);
        const asked = JSON.parse(request) as Record<string, unknown>;
        const wallet = isWalletRequest(asked);
        if (!answer) {
            let message = asked;
            try {
                if (wallet) message = toWire(asked, EITHER_CASE);
            } catch (e) {
                if (!(e instanceof TextRefusal)) throw e;
                return JSON.stringify({ ok: false, code: e.code, message: e.message });
            }
            throw new VaultSignal(key, service, account, message);
        }
        // In a browser that keeps the vault's storage apart under each app,
        // the vault's frame here has the account's keys only once the
        // vault's own page placed them (gofractally/psibase#2334, "keys in
        // each app's partition"). Where it has none (`partition`), the
        // visitor is taken the way that places them, as when a signature
        // finds no key (`sign`); the caller is answered "locked", as it is
        // for a vault that has to be unlocked first.
        if (!answer.ok && answer.code === "locked" && answer.detail?.partition === true) {
            if (this.parentOrigination && this.parentOrigination.origin !== window.origin) {
                noteKeyMissing(account);
                requestSignIn(enterRequestOf(answer));
            }
        }
        // The vault's page for this account goes with the answers that lead
        // to it, so that an app need not know where the vault is.
        if (answer.ok && ["status", "export-ticket", "import-ticket", "destroy-ticket"].includes(JSON.parse(request).op)) {
            // (In a role an app is not told the person, nor the person's page: host/acting.ts `vaultNamed`.)
            const named = vaultNamed(service, account, vaultPage(account), this.legacyTold);
            return JSON.stringify({
                ...answer,
                value: { ...(answer.value as object), account: named.account, page: named.page },
            });
        }
        // (The kept answer holds its bytes as bytes: a typed array written as JSON is no hex.)
        return JSON.stringify(wallet && answer.ok ? { ...answer, value: fromWire(asked, answer.value) } : answer);
    }

    requestPrompt(): never {
        if (this.inPreload) {
            throw new PromptSignal("preload-error");
        }
        throw new PromptSignal(isEmbedded ? "embedded-error" : "prompt");
    }

    call(args: QualifiedFunctionCallArgs): any {
        assertTruthy(this.context, "Uninitialized call context");

        const { service, plugin, intf, method, params } = args;
        // WHO IS SIGNED IN, ASKED BY A PLUGIN WHILE A ROLE IS IN USE: the account the page's app is told, never the
        // person (host/acting.ts `legacySaid`). The supervisor's own reads (`supervisorCall`) are the person's, as ever.
        if (this.legacyTold && service === "host" && (plugin === "accounts" || plugin === "login")) {
            const stack = this.context.stack.export();
            const said = legacySaid(stack[stack.length - 1] as string | undefined, this.legacyTold, intf, method);
            if (said.do === "answer") return said.value;
            if (said.do === "refuse") {
                // (Said where somebody looking can read it: which plugin asked for what.)
                console.debug(`Supervisor: ${String(stack[stack.length - 1])} asked host:${plugin} ${intf ?? ""}.${method} in a role: refused (${said.why})`);
                throw new Error(`host:${plugin} ${intf ?? ""}.${method}: ${said.why}`);
            }
        }
        // A CALL OF THIS FRAME'S OWN THAT ONLY ASKS (`ownReads`): THE OPEN TRANSACTION IS NOBODY'S TO CHANGE. Of the
        // transaction plugin such a call reaches NOTHING: whatever it has, now or later, is refused here, before the
        // plugin is called. (The token a plugin's queries are made with is the plugin `query-auth`'s, which is not
        // that plugin: it is reached as ever.)
        if (this.ownReads && service === "transact" && plugin === "plugin") throw new Error(`host: ${MAY_ONLY_READ}`);
        // (IN A ROLE, `roleCapture`: an action a plugin adds is noted, as its own service's. It is still added, so that
        // the plugins go on as ever up to the signature, which is where it ends.)
        if (this.roleCapture && service === "transact" && method === "add-action-to-transaction") {
            const stack = this.context.stack.export();
            const by = stack[stack.length - 1];
            const data: unknown = params?.[1];
            if (typeof by === "string" && typeof params?.[0] === "string" && data instanceof Uint8Array) this.roleCapture.actions.push({ service: by, method: params[0], data: toHex(data) });
        }
        const p = this.plugins.getAssertPlugin({ service, plugin });

        // (THE KEY STORE'S OWN `set-session`, for as long as it is the call on top: `sessionAnswered`. A plugin's call
        // made inside it BY THIS FUNCTION is another call, and the session's call stands again once that one ends. A
        // call on a resource (`callResource`) leaves it as it is: a request sent inside such a call is still read
        // as one of the session's call.)
        const outer = this.settingSession;
        this.settingSession = sessionCallOf(this.context.stack.peek(0)?.service, args);
        this.context.stack.push(args.service, toString(args));
        let ret: any;
        try {
            ret = p.call(intf, method, params);
        } finally {
            this.context.stack.pop();
            this.settingSession = outer;
        }

        return ret;
    }

    /** The key store's own call that sets an app's session, while it is the call on top (host/session-line.ts); undefined: any other call, or none. */
    private settingSession: SessionCall | undefined;

    /**
     * A PLUGIN'S REQUEST WAS ANSWERED (plugin/plugin-host.ts `sendRequest`). Where it is the key store's own request
     * that set an app's session, THE SIGN-IN PAGES' RECORD SAYS THE APP IS ENTERED AS THAT ACCOUNT, NOW: the dock's
     * sign-out asks for the sessions that record lists to be ended, and one with no line there was left standing
     * (gofractally/psibase#3742). host/session-line.ts says by what the session and its account are known, and why
     * the line waits for nothing that follows (the plugin may fail, the call may be cut off, this frame may go).
     * ONLY WHERE THE RECORD THIS FRAME SEES IS ONE IT WRITES (`writesLineHere`: the sign-in pages' own storage, or
     * under an app's page the dock shows). A frame kept apart under any other page writes nothing under the
     * record's name: the app's own "Log out" there counts on finding none (that file says how). HERE IS THE ONE
     * PLACE THAT ASKS IT; the record's writer does not.
     * The record's own writer writes it, as a sign-in page writes the choice made on it. A record that cannot be
     * written fails nothing of the plugin's: the node has answered, and the plugin is handed its answer as ever.
     * With no such call on top this is one comparison and a return, and must stay so: it is on the path of every
     * legacy plugin's request.
     */
    sessionAnswered(req: HttpRequest, response: HttpResponse): void {
        const set = sessionSet(this.settingSession, req, response);
        if (!set || !writesLineHere()) return;
        try {
            rememberChoice(set.app, set.account);
        } catch (e) {
            console.warn(`Supervisor: the record was not told that the app ${set.app} is entered as ${set.account}:`, e);
        }
    }

    callDyn(args: QualifiedDynCallArgs): any {
        const service = this.supervisorResourceCall(
            getResourceCallArgs(
                "host",
                "types",
                "api",
                "plugin-ref",
                args.handle,
                "get-service",
                [],
            ),
        );
        const plugin = this.supervisorResourceCall(
            getResourceCallArgs(
                "host",
                "types",
                "api",
                "plugin-ref",
                args.handle,
                "get-plugin",
                [],
            ),
        );
        const intf = this.supervisorResourceCall(
            getResourceCallArgs(
                "host",
                "types",
                "api",
                "plugin-ref",
                args.handle,
                "get-intf",
                [],
            ),
        );

        return this.call(
            getCallArgs(service, plugin, intf, args.method, args.params),
        );
    }

    callResource(args: QualifiedResourceCallArgs): any {
        assertTruthy(this.context, "Uninitialized call context");
        const { service, plugin, intf, type, handle, method, params } = args;
        const p = this.plugins.getAssertPlugin({ service, plugin });

        this.context.stack.push(service, toString(args));
        let ret: any;
        try {
            ret = p.resourceCall(intf, type, handle, method, params);
        } finally {
            this.context.stack.pop();
        }

        return ret;
    }

    private cleanupSessionState(): void {
        this.context = undefined;
        this.parentOrigination = undefined;
        this.embedder = undefined;
    }

    // This is an entrypoint that returns the JSON interface for a plugin.
    // (While a client plugin's transaction is open it waits behind it:
    // see `behindHostTransaction`.)
    getJson(callerOrigin: string, id: string, plugin: QualifiedPluginId): Promise<void> {
        const run = async () => {
            try {
                progressFor(callerOrigin);
                await networkNamePromise;
                this.setParentOrigination(callerOrigin);
                await this.preload([plugin]);
                const json = this.plugins.getPlugin(plugin).plugin.getJson();
                this.replyToParent(id, json);
            } catch (e) {
                this.replyToParent(id, e);
            } finally {
                progressOver();
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        return this.behindHostTransaction(run);
    }

    // This is an entrypoint for apps to preload plugins.
    // Intended to be used on pageload to prepare the plugins that an app requires,
    //   which accelerates the responsiveness of the plugins for subsequent calls.
    preloadPlugins(
        callerOrigin: string,
        id: string,
        plugins: QualifiedPluginId[],
    ): Promise<void> {
        const run = async () => {
            let result: unknown = null;
            try {
                progressFor(callerOrigin);
                await networkNamePromise;
                this.setParentOrigination(callerOrigin);
                await this.preload(plugins);
            } catch (e) {
                result = e;
            } finally {
                progressOver();
                this.plugins.disposeAll();
                this.replyToParent(id, result);
                this.cleanupSessionState();
            }
        };
        return this.behindHostTransaction(run);
    }

    // A page's preload and its getJson run at once, as they always have:
    // they are on every page's load path, and a preload overlaps the
    // page's first call. The one time they wait is while a client plugin's
    // transaction is open (`hostTx` set: from its first check to its end,
    // the wait for the vault's signature included): then they take a turn
    // in `entryQueue`, behind the whole of it, so that nothing of theirs
    // (they dispose the plugins and clear the call context when they end)
    // runs between two rounds of the transaction.
    //
    // THE ONE WINDOW, left on purpose: a preload that was ALREADY RUNNING
    // when a client plugin's transaction opens is not stopped and not
    // waited for. It adds nothing to a transaction. The worst it does is
    // clear the call context when it ends, which fails the submit, and a
    // submit that fails sends nothing: it fails closed. That is why
    // preloads are not queued outside a host transaction, and why this
    // must not be "fixed" into something that waits on the load path.
    private behindHostTransaction(run: () => Promise<void>): Promise<void> {
        if (!this.hostTx) return run();
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // Calls from this tab run one at a time: the loader and the call context
    // belong to the tab and are not re-entrant. A page's call, the
    // questions about who is signed in and a client plugin's
    // transaction (`hostSubmit`, which is one entry from its first check to
    // its end, the wait for the vault's signature included) are entries of
    // this queue. A page's preload and getJson are not, except while a
    // client plugin's transaction is open (`behindHostTransaction`).
    private entryQueue: Promise<unknown> = Promise.resolve();

    // STOPGAP (#2311 phase 4), for own-events.ts only: the app the calling
    // page belongs to and the signed-in user's query token for it. It takes
    // its turn like a plugin call, because finding the token is one.
    ownEventsIdentity(callerOrigin: string): Promise<OwnEventsIdentity> {
        const run = async () => {
            await this.seedFromVault(callerOrigin).catch(() => undefined);
            try {
                await networkNamePromise;
                this.setParentOrigination(callerOrigin);
                await this.preload([pluginId("host", "auth")]);
                const { app, origin } = this.parentOrigination!;
                assertTruthy(app, "Root app unrecognized");
                return { app, origin, token: this.getActiveQueryToken() };
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    /** The pages this frame has already looked for a sign-in to take up for (`seedFromVault`). */
    private seedTried = new Set<string>();

    /** The pages this frame has already entered as the dock's account, or found so (`seedFromDock`). */
    private dockTried = new Set<string>();

    /**
     * UNDER THE DOCK THE APP IS ENTERED AS THE DOCK'S ACCOUNT, BY THIS FRAME, WITH NO ROUND (2026-12-10; the owner:
     * "I shouldn't have to sign in to every app with a redirect").
     *
     * An app's page that uses this legacy frame (any page that asks `getSupervisor()`) is served here as
     * whoever THE APP is entered as on this device: a record the sign-in page writes when the visitor chooses an
     * account for the app ("Continue as"). In the dock that was one round per app, per account. The dock's rule is
     * ONE ACCOUNT FOR EVERY APP IN IT, THE DOCK'S, and a page that uses `clientPlugin()` there already acts as it
     * with no record of its own (the dock's one frame of this host; host/shell.ts). So, once for a page: when the
     * browser says this frame's page is an app's page shown by the dock (`underDock`: exactly the app's page and,
     * at the top, `home`'s; the browser's word, never a message's), and the plugins say the app is entered as
     * somebody else than `home` is, or as nobody, the plugins are told that the app is entered as the dock's
     * account, exactly as the sign-in page tells them (`login-for`: the vault signs the sign-in with the account's
     * key, which it holds; no key leaves it), and the public device record follows (`sessionAnswered`: the line
     * this frame writes where the node sets a session for the key store; under the dock it is written whatever
     * storage this frame sees, host/session-line.ts `writesLineHere`).
     *
     * WHAT IT RESTS ON. The dock is the network's own page (host/origin.ts says why it is admitted); it frames only
     * the apps of the network's list, each at its own origin; and the person is signed in to it. "An app learns of
     * an account only at the visitor's word" becomes "opening an app in the dock is that word". WHAT THE APP GAINS
     * is what its page in the dock has through the dock's one frame already: its own plugin, as the dock's account,
     * under every check this supervisor makes (its own actions signed unasked, anything else asked of the person:
     * consent.ts and the plugins' permission prompts). It gains no token, no key and no other app's data.
     *
     * WHAT IT CHANGES OUTSIDE THE DOCK: the record is the device's, so the app's page at ITS OWN ADDRESS is from
     * then on entered as that account too, here (and after a switch in the dock, as the new one). On a network
     * that gates an app's pages (a session at the app's host), that address still takes the sign-in page's step for
     * its cookie; it is then no question, the account being chosen already.
     *
     * NOT WHERE THE BROWSER LISTS NO ANCESTORS (Firefox): this frame then answers no page in the dock at all
     * (`underDock` admits nothing), as before. If the vault holds no key for the account or is locked, nothing is
     * entered and the page is served as it was (it shows its own "sign in").
     *
     * Called inside a turn of `entryQueue`, with no call in progress.
     */
    private async seedFromDock(callerOrigin: string): Promise<void> {
        if (this.dockTried.has(callerOrigin) || !underDock()) return;
        const above = window.location.ancestorOrigins;
        if (above[0] !== callerOrigin) return;
        this.dockTried.add(callerOrigin);
        const enteredAs = async (origin: string): Promise<{ app: string | undefined; user: string | undefined }> => {
            try {
                await networkNamePromise;
                this.setParentOrigination(origin);
                const app = this.parentOrigination?.app;
                await this.preload([pluginId("host", "auth")]);
                const user: string | undefined =
                    this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? undefined;
                return { app, user };
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const dock = await enteredAs(above[1]);
        if (dock.app !== DOCK_APP || !dock.user) return;
        const page = await enteredAs(callerOrigin);
        if (!page.app || page.app === DOCK_APP || page.user === dock.user) return;
        // As this origin's own page: only Supervisor may tell the plugins who an app is entered as.
        // (THE DEVICE'S RECORD IS WRITTEN IN THAT CALL, where the node answers the request that sets the app's
        // session: `sessionAnswered`, which writes under the dock also where this frame is kept apart. Nothing is
        // written here after it.)
        await this.lockedEntry(
            window.origin,
            `${OWN_CALL}${window.crypto.randomUUID()}`,
            getCallArgs("host", "login", "admin", "login-for", [page.app, dock.user]),
            performance.now(),
        );
    }

    /**
     * WHO THE PAGE'S APP IS ENTERED AS, WHERE THIS FRAME'S STORAGE IS ITS OWN
     * (gofractally/psibase#2376). In a browser that keeps a framed origin's
     * storage apart under each top-level page (Safari), this frame under an
     * app's page sees nothing the sign-in pages recorded: the plugins here
     * find nobody signed in, though the visitor was just entered and the
     * vault's own page placed the account's keys for this app with the
     * vault's frame beside this one. So, once for a page: if this browser
     * is signed in and this frame is kept apart, or sees the sign-in pages'
     * record name an account for the app of which the plugins here know
     * nothing (signed-mark.ts `asksVault`), the
     * vault's frame is asked which account's keys were placed here for the
     * app last; if the plugins do not already say that account, and those
     * keys were placed since this frame last took a sign-in up (so: a first
     * entry, or the visitor entered the app as another account), the
     * plugins are told, as the sign-in page tells them, that the app is
     * entered as that account (`adopt-vault-account-for`). The record is
     * then this partition's own.
     *
     * What it rests on: the vault's frame names an account only for a grant
     * that the vault's own page made for THIS app after the visitor chose
     * the account, and that still stands (its epoch). Nothing a page says
     * is used. A browser that shares storage hears from the vault's frame that it keeps no grants, and nothing follows.
     *
     * The vault's frame keeps the grants of every account the app was
     * entered as here, side by side: this frame says nothing to it of who
     * the app is entered as, and nothing is dropped on a switch. Going back
     * to an account whose grant is there places nothing anew: the vault's
     * frame notes that grant as placed at that moment, on a statement the
     * account's own key signed on the sign-in page (Vault enter/
     * statement.ts), and it is "placed last" here as a new grant would be.
     * A grant goes when its epoch is behind (signed out of the browser, the
     * vault locked by its holder, keys destroyed) or a newer one for the
     * same account takes its place.
     *
     * Called inside a turn of `entryQueue`, with no call in progress.
     */
    private async seedFromVault(callerOrigin: string): Promise<void> {
        if (callerOrigin === window.origin) return;
        await this.seedFromDock(callerOrigin).catch((e) => console.debug(`Supervisor: ${(e as Error)?.message ?? e}`));
        if (this.seedTried.has(callerOrigin)) return;
        const apart = signedButApart();
        // (Not signed in: nothing is read and nobody is asked.)
        if (!apart && !signed()) return;
        this.seedTried.add(callerOrigin);
        const read = () => this.enteredAt(callerOrigin);
        const before = await read();
        const app = before?.app;
        if (!before || !app) return;
        // (Where the sign-in pages' record is seen: only if it names an account for the app and the plugins here do not say that account. signed-mark.ts `asksVault`.)
        if (!asksVault(apart, apart ? undefined : (await import("./sign-in/device")).accountFor(app) || undefined, before.user)) return;
        const answer = await vaultRequest("host", "host", { op: "ks/held", app });
        const held = answer.ok ? answer.value : undefined;
        // (Where the vault's frame says it is not kept apart, neither is this one: said once, by the mark. signed-mark.ts `vaultSaid`.)
        vaultSaid(held);
        // The account whose keys were placed here last: who the app was last entered as (signed-mark.ts `placedLast`).
        const placed = placedLast(held);
        if (!placed) return;
        const { account: latest, at } = placed;
        // What this frame took up last for the app, in its own storage: the keys' account and when they were placed.
        const MARK = takenUpKey(app);
        const note = () => this.noteTakenUp(app, placed);
        if (before.user === latest) return note();
        // The plugins say another account, or nobody. Keys placed SINCE the last take-up are a new
        // entry (the visitor switched accounts, or signed in again) and are followed. Keys that
        // were already here when the plugins last agreed are not: the visitor logged out of the
        // app here since, and is not signed back in by what was left behind.
        try {
            const taken = JSON.parse(window.localStorage.getItem(MARK) ?? "null") as { at?: number } | null;
            if (taken && typeof taken.at === "number" && taken.at >= at) return;
        } catch {
            // Unreadable: as if nothing had been taken up.
        }
        // As this origin's own page: only Supervisor may tell the plugins who an app is entered as.
        // (`OWN_CALL`: nothing is posted for it, neither an answer nor progress.)
        await this.lockedEntry(
            window.origin,
            `${OWN_CALL}${window.crypto.randomUUID()}`,
            getCallArgs("host", "login", "admin", "adopt-vault-account-for", [app, latest]),
            performance.now(),
        );
        if ((await read())?.user === latest) note();
    }

    /** The app of the page at `callerOrigin`, and who the plugins here say it is entered as; undefined where that cannot be read. Called inside a turn of `entryQueue`, with no call in progress. */
    private async enteredAt(callerOrigin: string): Promise<{ app: string | undefined; user: string | undefined } | undefined> {
        try {
            await networkNamePromise;
            this.setParentOrigination(callerOrigin);
            const app = this.parentOrigination?.app;
            await this.preload([pluginId("host", "auth")]);
            const user: string | undefined =
                this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? undefined;
            return { app, user };
        } catch (e) {
            console.debug(`Supervisor: who ${callerOrigin} is entered as could not be read (${(e as Error)?.message ?? e})`);
            return undefined;
        } finally {
            this.plugins.disposeAll();
            this.cleanupSessionState();
        }
    }

    /** What this frame took up last for `app`, noted in its own storage (signed-mark.ts `takenUpKey`): the keys' account and when they were placed. */
    private noteTakenUp(app: string, placed: { account: string; at: number }): void {
        try {
            window.localStorage.setItem(takenUpKey(app), JSON.stringify({ account: placed.account, at: placed.at }));
        } catch {
            // No storage: it is asked again on the next load.
        }
    }

    /**
     * For the frame in an app's entering page (arrive.ts): a new account, made on the vault's own
     * page, has just been given the session of the app at `callerOrigin`. The plugins are told the
     * app is entered as it, as a sign-in page tells them, in this frame's turn.
     *
     * THAT TELLING IS A TAKING UP, AND IS NOTED AS ONE (`held`: what the vault's frame beside the arriving frame
     * answered to `ks/held` for the app, as it came). Where that frame is kept apart (Safari), the app's own frame
     * loads next in the same storage and asks whether anything is left to take up (host/entered-as.ts
     * `nothingLeft`): with no note it found "something", and loaded this whole legacy path on the account's first
     * page to learn that the app is entered as the account that had just arrived. So, exactly as `seedFromVault`
     * notes what it took up: where the vault's frame names THE ARRIVING ACCOUNT as the one whose keys were placed
     * last, and the plugins, read again, now say that account, the account and the moment those keys were placed
     * are noted. Nothing else is: keys placed since (another account in another tab, this one again after it left)
     * are at another moment than the note names and are taken up as ever; a telling the plugins did not take leaves
     * no note, and the app's frame takes the sign-in up itself.
     */
    arrivedAs(callerOrigin: string, account: string, held?: unknown): Promise<void> {
        const run = async () => {
            await networkNamePromise;
            // (The app as the plugins know it: `setParentOrigination`, which the call below sets for this origin itself.)
            const app = serviceFromOrigin(callerOrigin);
            if (!app) throw new Error("not an app's page");
            await this.lockedEntry(
                window.origin,
                `${OWN_CALL}${window.crypto.randomUUID()}`,
                getCallArgs("host", "login", "admin", "adopt-vault-account-for", [app, account]),
                performance.now(),
            );
            const placed = placedLast(held);
            if (placed?.account !== account) return;
            const now = await this.enteredAt(callerOrigin);
            if (now?.app && now.user === account) this.noteTakenUp(now.app, placed);
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    /** `seedFromVault` in its turn: for the host-only frame, before it reads the session itself. */
    seedFor(callerOrigin: string, again = false): Promise<void> {
        const run = () => {
            // `again`: the app has just been entered as another account, in a window of the
            // supervisor's own (entered-message.ts): the vault's frame is asked once more.
            if (again) this.seedTried.delete(callerOrigin);
            return this.seedFromVault(callerOrigin).catch((e) => console.debug(`Supervisor: ${(e as Error)?.message ?? e}`));
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    /**
     * For the legacy frame (main.ts), told by the supervisor's switching page that `app` has just
     * been entered as another account (entered-message.ts): the sign-in the vault's frame holds
     * for the app's pages is taken up again, now, for each such page this frame has answered.
     */
    async seedAgain(app: string): Promise<void> {
        for (const origin of [...this.seedTried]) if (serviceFromOrigin(origin) === app) await this.seedFor(origin, true);
    }

    // For host/frame.ts only (the host of client plugins): who the calling
    // page's app is entered as, and their query token for it. Like
    // `ownEventsIdentity`, it takes its turn and loads `host:auth`; the
    // host remembers the answer so that it is not asked on every page load.
    hostIdentity(callerOrigin: string): Promise<{ user: string | undefined; token: string | undefined }> {
        const run = async () => {
            await this.seedFromVault(callerOrigin).catch(() => undefined);
            try {
                await networkNamePromise;
                this.setParentOrigination(callerOrigin);
                await this.preload([pluginId("host", "auth")]);
                const user: string | undefined =
                    this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? undefined;
                return { user, token: user ? this.getActiveQueryToken() : undefined };
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // For host/sign-out.ts only: the app of the calling page is logged out, as
    // the sign-in page has it done for an app (`host:login` logout: the
    // user's token for the app is retired, the app's host is told to drop its
    // session cookie, the record of who the app is entered as is removed).
    // The app is the calling page's own, by its origin: this takes no name.
    // It takes its turn as `hostIdentity` does.
    /** Logs the app of `callerOrigin` out. Answers the account it was entered as, where the key store knew one. */
    hostSignOut(callerOrigin: string): Promise<string | undefined> {
        const run = async (): Promise<string | undefined> => {
            // (Where this frame is kept apart, what it knows of the app's sign-in is taken up first: there is
            // nothing to retire otherwise.)
            await this.seedFromVault(callerOrigin).catch(() => undefined);
            try {
                await networkNamePromise;
                this.setParentOrigination(callerOrigin);
                await this.preload([pluginId("host", "auth"), pluginId("host", "login")]);
                // (Asked before the record of it goes: who is leaving. sign-out.ts tells the vault, for the dock.)
                let was: string | undefined;
                try {
                    const user = this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", []));
                    was = typeof user === "string" && user ? user : undefined;
                } catch {
                    was = undefined;
                }
                this.supervisorCall(getCallArgs("host", "login", "api", "logout", []));
                return was;
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // For host/sign-out.ts only, AND ONLY FOR THE DOCK'S SIGN-OUT (the person's): the app at `appOrigin`, another
    // app than the calling page's, is logged out as `hostSignOut` logs the calling page's out (the same plugin
    // call: the account's token for the app retired at the node, the app's host told to drop its session cookie,
    // the record of who the app is entered as removed), IF THE KEY STORE SAYS IT IS ENTERED AS `account`, AND
    // ONLY THEN. An app the key store has entered as another account is that account's: it is not touched, and
    // the caller is told whose it is. Nothing is taken up first (`seedFromVault`): a sign-in this frame's store
    // never heard of has no token here to retire. `appOrigin` and `account` are the caller's to establish (the
    // origin of an app of this network, made by this frame; the account that is leaving, by the key store's own
    // word or the sign-in pages' record): neither is ever a page's word. A failure of any part rejects.
    /** Logs the app at `appOrigin` out if the key store has it entered as `account`. Answers who it was entered as; nobody: undefined. */
    hostSignOutAs(appOrigin: string, account: string): Promise<string | undefined> {
        const run = async (): Promise<string | undefined> => {
            try {
                await networkNamePromise;
                this.setParentOrigination(appOrigin);
                await this.preload([pluginId("host", "auth"), pluginId("host", "login")]);
                const user = this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", []));
                const was = typeof user === "string" && user ? user : undefined;
                // (The logout is host:login's, as in `hostSignOut`: host:accounts keeps the record and has no logout to call.)
                if (was === account) this.supervisorCall(getCallArgs("host", "login", "api", "logout", []));
                return was;
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // The client plugin's transaction being signed, if one is: what the check
    // allowed, and how many transactions have left for it (one may).
    // `seen`: pushes that reached the door; `passed`: those let through.
    // `block`: the block the node said the pushed transaction is in (0: it did not say).
    // `floor`: the block below which the session then reads nothing (`block`, or the reply's stamp where no block is named).
    // `actions`: how many actions the transaction has: what leaves is compared with exactly them (`why`).
    // `answers`: what each of those actions answered IN THAT BLOCK, as the node's reply said it (host/answers.ts);
    //            undefined: it did not say, or named no block.
    // `left`: a push of this submit passed the door, in any of its signings: the signed transaction LEFT FOR THE NODE.
    //         Never reset while the submit lasts (`seen` and `passed` begin again when it is signed again for its
    //         sequence). A submit that fails after it says so on its failure (`hostSubmit`: host/failure.ts `markSent`).
    private hostTx:
        | {
              /** Why what is about to be pushed is not what was checked; undefined: it is. */
              why(packedSigned: Uint8Array, made: readonly KeyStoreSignature[]): string | undefined;
              /** The signatures the key store made since this transaction was started (`sign`). */
              made: KeyStoreSignature[];
              seen: number;
              passed: number;
              block: number;
              floor: number;
              actions: number;
              answers: Uint8Array[] | undefined;
              left: boolean;
              /**
               * The app it is for and, where that is not the page's own, the page that shows it (Home); and,
               * for a transaction no page asked for (`HostTransaction.background`), that it is one, with the words its
               * host gave for it: for the log of what is sent.
               */
              sentFor: { app: string; shell?: string; background?: true; words?: string };
          }
        | undefined;

    /** The app the client plugin's transaction being signed is for, if one is being signed: what the log of what is sent files a push under (host/signed-log.ts). */
    sendingFor(): { app: string; shell?: string; background?: true; words?: string } | undefined {
        return this.hostTx?.sentFor;
    }

    // THE HEAD A TRANSACTION IS SIGNED FOR (host/signing-head.ts; doc/consensus/claims.md, section 8).
    //
    // `signing`: the signing in progress, from just before the rounds of a `hostSubmit` or of a page's call
    // (`lockedEntry`) to their end, and anew where a transaction is signed again for its sequence
    // (`signedElsewhere`). It holds its ONE reading of the head across the rounds, so that a transaction made
    // again is built for the head that was signed for; and it is gone when the rounds are over, so that nothing
    // made later is held to it. `finishing`: this frame is inside the legacy plugin's `finish-tx` (`finishTx`),
    // where the transaction is built, signed and pushed: only then is a signing IN HAND, and a plugin's GET of
    // the chain's head answered by the signing's head (`headForSigning`; plugin/plugin-host.ts). Anywhere else
    // that GET is the ordinary query it was (a plugin may read the head to show a time).
    //
    // `readHead`: what asks the node for its head: this origin's own node, by one request of the host's own
    // (a test gives another). `signingClock`: the host's own clock, in ms, that a transaction's life is counted on.
    readHead: () => HeadAnswer = () => askNode(HEAD_PATH);
    signingClock: () => number = () => Date.now();
    // `readKeyHashes`: THE HASHES A KEY'S CLAIM OF `user` MAY CARRY (host/key-ids.ts; gofractally/psibase#3275), each
    // as its text of 64 hex digits, read now from this origin's own node (its list of key checkers, and the user's
    // own record through `ask`: the record's prepared query, answered in bytes). Asked by every round's check
    // (`checkHostSubmit`), whose answer the door holds that round's push to (consent.ts `whyNotSigned`); nothing of
    // it is kept here. (A test gives another.)
    readKeyHashes: (user: string, ask: (service: string, request: Uint8Array) => Promise<Uint8Array | undefined>) => Promise<readonly string[]> = async (user, ask) =>
        (await import("./host/key-ids")).readKeyHashes(user, ask);
    // `readSigner`: HOW `user`'S ACCOUNT SIGNS, as the chain says it now (host/how-signed.ts): it decides who makes a
    // client plugin's transaction (`hostSubmit`). `maker`: the psibase library's maker of transactions
    // (host/maker.ts), loaded once. `pushSigned`: a transaction this host made, sent to this network's node to be
    // answered when its block is published; the node's status and its body as text. (A test gives each another.)
    readSigner: (user: string, ask: Ask, askPrepared: AskPrepared) => Promise<HowSigned> = async (user, ask, askPrepared) =>
        (await import("./host/how-signed")).readSigner(user, ask, askPrepared);
    maker: () => Promise<Maker> = () => loadMaker();
    pushSigned: (signed: Uint8Array) => Promise<{ status: number; body: string }> = async (signed) => {
        const url = siblingUrl(null, "transact", "/push_transaction?wait_for=block");
        // (Under the token the legacy `transact` plugin's push went out under: the user's for this app, or the guest's.)
        const token = this.getActiveQueryToken() ?? guestBearerFor(url);
        const answer = await fetch(url, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream", Accept: "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
            body: new Blob([signed as BlobPart]),
        });
        return { status: answer.status, body: await answer.text() };
    };
    private signing: Signing | undefined;
    private finishing = false;
    private finishPosted = false;

    /** A signing begins: its head is not read yet (it is read where the signer first asks for it, inside `finish-tx`). */
    private beginSigning(): void {
        this.signing = new Signing(this.readHead, this.signingClock);
    }

    /** A sentence of the host's own as its reader gets it: with the kind `host` for a client plugin's transaction, as a plain sentence for a page's call. */
    private hostSays(words: string): string {
        return this.hostTx ? `host: ${words}` : words.charAt(0).toUpperCase() + words.slice(1);
    }

    /**
     * THE SIGNING'S HEAD, for a plugin that asks for the chain's head (plugin/plugin-host.ts `sendRequest`).
     * undefined: no signing is in hand (this frame is not inside `finish-tx`), and the request is an ordinary
     * query. Inside `finish-tx`: the node's own bytes as the signing read them, the first time by asking the
     * node, after that as they are held. Where that reading gave no head the call ENDS HERE with the outcome's
     * sentence (an Error, which the plugins' glue does not turn into a plugin's result): no plugin goes on to
     * sign after it, and the node is not asked a second time.
     */
    headForSigning(): HttpResponse | undefined {
        const signing = this.signing;
        if (!signing || !this.finishing) return undefined;
        const read = signing.head();
        if (read.is !== "head") throw new Error(this.hostSays(whyNoHead(read)));
        return { status: 200, headers: [{ key: "content-type", value: "application/octet-stream" }], body: { tag: "bytes", val: read.packed.slice() } };
    }

    // An older page's transaction has no hostTx. Only the final post from
    // Supervisor → transact:admin → host:http may leave during finishTx.
    // A signer or a plugin called by the signer is not that post.
    takeFinishingPush(): boolean {
        const stack = this.context?.stack;
        if (!this.finishing || this.finishPosted || stack?.peek(0)?.service !== "host" ||
            stack.peek(1)?.service !== "transact" || stack.peek(2)?.service !== "supervisor") return false;
        if (!underDock() && !(this.parentOrigination?.app === DOCK_APP &&
            window.parent !== window && window.parent === window.top)) return false;
        this.finishPosted = true;
        return true;
    }

    /** The legacy plugin's `finish-tx`: the one stretch in which a signing is in hand. */
    private finishTx(): any {
        this.finishPosted = false;
        this.finishing = true;
        try {
            return this.supervisorCall(getCallArgs("transact", "admin", "admin", "finish-tx", []));
        } finally {
            this.finishing = false;
        }
    }

    // The node's answer to a request a plugin made (plugin/plugin-host.ts),
    // for one thing only: while a client plugin's transaction is being
    // signed, the block its push is in, which the plugin that submitted is
    // told (`Applied.block`) and below which the host then reads nothing,
    // and what the transaction's actions answered in that block.
    // The block is the NODE'S OWN WORD or it is not said: the reply to a
    // push is a `PushReply` (packages/system/Transact/PUSH-LEVELS.md), and
    // the block is its `block.number` when its `outcome` is "ok" and its
    // `level` is "block" or "final" (`checkOutgoing` asks for `block`: the
    // reply comes when the block is published, so a read at that floor has
    // the write). Any other reply names NO block and no floor: a block is
    // never guessed, and a trial that passed (`speculative`) is not a block:
    // it is a provisional accepted (it looks good to that node; forwarded;
    // waiting to hear from the producers): in no block, and that node may
    // be the only holder (packages/system/Transact/PUSH-LEVELS.md).
    // Like `checkOutgoing`, with no host
    // transaction open this is one comparison and a return, and must stay
    // so: it is on the path of every legacy plugin's request.
    pushAnswered(req: HttpRequest, response: HttpResponse): void {
        const guard = this.hostTx;
        if (!guard) return;
        try {
            if (response.status !== 200 || !new URL(req.uri, window.location.href).pathname.endsWith("/push_transaction")) return;
            const block = blockOfPushReply(response.body?.val);
            guard.block = block;
            guard.floor = block;
            // WHAT THE TRANSACTION'S ACTIONS ANSWERED IN THAT BLOCK (host/answers.ts), from the same reply and only
            // with the block: an answer is of the execution in the block the receipt names, so a reply that names
            // none says none. Every action's, or nothing; the plugin that submitted is handed its own (host.ts).
            guard.answers = block ? answersOfPushReply(response.body?.val, guard.actions) : undefined;
            // (Said once per transaction, for whoever looks.)
            console.debug(
                `client host: the pushed transaction's block is ${block || "not said by the node's reply"}; what its ${guard.actions} action(s) answered is ${guard.answers ? "read from the reply" : "not said"}`,
            );
        } catch {
            // What cannot be read is not said: the transaction's outcome does not depend on it.
        }
    }

    // Every request a plugin makes passes here before it is sent
    // (plugin/plugin-host.ts). While a client plugin's transaction is being
    // signed, a transaction that is pushed must have EXACTLY the actions
    // that were checked (as many, in order, the same sender, service,
    // method and bytes) and EXACTLY the checked evidence after the key
    // store's own claim and proof (consent.ts `whyNotSigned`: claim for
    // claim, proof for proof; none checked: none leaves), the key store's
    // own claim must be THE KEY IT SIGNED WITH and its proof THE SIGNATURE IT
    // MADE (both seen by this frame's own `sign`), and one is pushed, no more.
    // Otherwise nothing is sent and the call fails: a mismatch PREVENTS.
    //
    // WHERE the comparison is, and why it cannot be raced. The legacy
    // `transact` plugin packs the transaction, has it signed and pushes it
    // inside one call (`finish-tx`); this frame sees the packed bytes only
    // when that call hands them to be sent. The signature is the vault's
    // (`sign`): the vault is shown a digest, not the transaction, so the
    // comparison cannot be made before the signature. It is made HERE,
    // after the signature exists and BEFORE the push: the signature of a
    // transaction that differs is in this frame's memory and is dropped
    // with it; it is sent to nobody. (When this host packs the transaction
    // itself, from the actions it checked, what is hashed is what was
    // checked, before the vault is asked. The vault is never shown a
    // transaction: it signs a hash. Until then this one must stand.)
    // Between the first check and the push nothing else
    // runs with the plugins: `hostSubmit` is ONE entry of this
    // supervisor's queue from its first check to its end, the wait for the
    // vault included (`entryQueue`; the argument is written out where the
    // vault is asked), each round of it is inside the Web Lock every
    // transaction of this origin takes (`withTransactionLock`), and within
    // a round, from `start-tx` to the push, it is synchronous code. What
    // could still differ is what a plugin called DURING that code adds to
    // the open transaction (a sender hook, a latch): that is
    // exactly what this comparison catches (host-submit.test.ts: an action
    // appended, prepended, missing or changed is not pushed).
    //
    // THIS IS ON THE PATH OF EVERY REQUEST OF EVERY LEGACY PLUGIN, of every
    // legacy page. With no client plugin's transaction open (`hostTx`
    // undefined: always, for a legacy page's call) and no head read for a
    // signing (`signing`: none until a call's `finish-tx` asks for the
    // chain's head) it is TWO comparisons and a return: it reads nothing
    // of the request, allocates nothing, changes nothing and cannot throw.
    // IT MUST STAY SO: anything added here goes below the first line.
    //
    // A PAGE'S CALL WHOSE SIGNING READ THE HEAD (host/signing-head.ts) is
    // held to ONE thing where its transaction leaves: a hash-mode
    // transaction whose signature came later than it can live is not
    // pushed, and the page is answered that in one plain sentence
    // (`whyTooLate`). Nothing else of a page's push is compared, and bytes
    // that cannot be read as a transaction leave as they always did, for
    // the node to answer.
    //
    // And it is a door a transaction must be SEEN to pass: `hostSubmit`
    // requires afterwards that exactly one push passed here. A legacy
    // plugin that sent nothing, or sent the transaction somewhere this
    // does not look, has not sent the checked transaction.
    checkOutgoing(req: HttpRequest): void {
        // IN A ROLE NOTHING IS PUSHED FROM HERE: the call ends where its transaction would leave.
        // AND FOR A CALL OF THIS FRAME'S OWN THAT ONLY ASKS (`ownReads`) NOTHING IS PUSHED AT ALL: refused.
        if (this.roleCapture || this.ownReads) {
            let at: string;
            try {
                at = new URL(req.uri, window.location.href).pathname;
            } catch {
                at = req.uri;
            }
            if (at.endsWith("/push_transaction")) {
                if (this.ownReads) throw new Error(`host: ${MAY_ONLY_READ}`);
                if (this.roleCapture) {
                    this.roleCapture.stopped = true;
                    throw new RoleSignal();
                }
            }
        }
        const guard = this.hostTx;
        const held = this.signing?.held();
        if (!guard && !held) return;
        let path: string;
        try {
            path = new URL(req.uri, window.location.href).pathname;
        } catch {
            path = req.uri;
        }
        if (!path.endsWith("/push_transaction")) return;
        const body = bytesOf(req.body?.val);
        if (!guard) {
            // A PAGE'S CALL: too late, or as it always was.
            const late = held ? whyTooLate(body, held.head, held.sinceMs) : undefined;
            if (late !== undefined) throw new Error(this.hostSays(late));
            return;
        }
        if (guard.seen++ > 0) throw new Error("host: one transaction is sent for a client plugin's request, not two");
        // (The words say what differs: an account that signs with something other than one key is told so.)
        const why = guard.why(body, guard.made);
        if (why !== undefined) throw new Error(`host: ${why}`);
        // A CLIENT PLUGIN'S TRANSACTION WAITS FOR ITS BLOCK, NOT FINALITY:
        // the push is sent with `wait_for=block` (the body is untouched;
        // only this one checked request's address gains the query). The
        // reply comes when a block containing the transaction is published,
        // or at once when its trial fails; it names the block
        // (`pushAnswered`), and what the page reads next, at that floor, has
        // the write. Finality is a later status. The legacy `transact`
        // plugin asks for `block` itself; should its address ever ask for
        // another level, the request is refused, not rewritten.
        // A legacy page's own push is not touched (no host transaction is open).
        const address = new URL(req.uri, window.location.href);
        const asked = address.searchParams.get("wait_for");
        if (asked !== null && asked !== "block")
            throw new Error(`host: a client plugin's transaction waits for its block, and the push asks to wait for \`${asked}\``);
        address.searchParams.set("wait_for", "block");
        req.uri = address.toString();
        guard.passed++;
        guard.left = true;
    }

    // A CLIENT PLUGIN'S TRANSACTION THAT THIS HOST MAKES ITSELF (host/host-makes.ts has the order and why): the doors
    // it is given are this frame's own. `guard`: the open host transaction, which is told what left and for whom.
    // `id`: the id of the transaction that was applied, as the maker gave it for the one pushed last (32 bytes).
    private async hostMakesIt(
        page: App,
        user: string,
        transaction: HostTransaction,
        shell: string | undefined,
        own: OwnKeys | undefined,
        signer: Signer,
        guard: { left: boolean; sentFor: { app: string; shell?: string; background?: true; words?: string } },
    ): Promise<{ block: number; floor: number; answers?: Uint8Array[]; id: Uint8Array }> {
        const { signerOutOfBounds } = await import("./host/consent");
        const maker = await this.maker().catch((e: unknown) => {
            throw new Error(`host: the transaction maker could not be loaded (${String((e as Error)?.message ?? e)}): nothing was signed`);
        });
        const entered = () => this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) === user;
        const { reply, id } = await hostMakes(user, signer, {
            maker,
            check: async () => {
                if (!entered()) throw new Error(`not-signed-in: this app is no longer entered as ${user}`);
                const checked = await this.checkHostSubmit(page, user, transaction, shell, own);
                // (The bound the legacy signer had is kept: what is served does not change with who makes it.)
                const tooMuch = signerOutOfBounds(checked.evidence);
                if (tooMuch) throw new Error(`host: evidence: ${tooMuch}`);
                return checked;
            },
            readHead: this.readHead,
            now: this.signingClock,
            kept: () => keptSequence(user),
            keep: (sequence) => keepSequence(user, sequence),
            raise: (last) => raiseSequence(user, last),
            publishing: (line) => console.log(line),
            again: () => console.debug("client host: the transaction's sequence was used by one signed elsewhere; it is signed again with the next"),
            locked: withTransactionLock,
            sign: async (digest, key) => {
                // (The bytes the maker made, as they are: the message carries bytes, and so does its answer.)
                const answer = await vaultRequest("host", "host", { op: "ks/sign", digest, publicKey: key });
                if (!answer.ok) throw this.vaultDidNotSign(answer, user);
                return signatureOf(answer, (why) => new Error(`host: the vault's answer was not understood (${why}): nothing was sent. Load the page again.`));
            },
            entered,
            push: async (signed) => {
                const sent = noteSending(signed, { path: "plugin", ...guard.sentFor }, siblingUrl(null, "transact", "/push_transaction"));
                guard.left = true;
                let answer: { status: number; body: string };
                try {
                    answer = await this.pushSigned(signed);
                } catch (e) {
                    noteAnswered(sent, 0);
                    throw new Error(`host: the node did not answer the transaction (${String((e as Error)?.message ?? e)}): nothing is known of it`);
                }
                noteAnswered(sent, answer.status, answer.body);
                return answer;
            },
            chainLast: async () => {
                try {
                    const said = await this.ask("accounts", `query { getAccount(accountName: ${JSON.stringify(user)}) { txSequence } }`);
                    const last = said === undefined ? undefined : (JSON.parse(said) as { data?: { getAccount?: { txSequence?: unknown } | null } }).data?.getAccount?.txSequence;
                    return typeof last === "number" ? last : undefined;
                } catch {
                    return undefined;
                }
            },
        });
        const block = blockOfPushReply(reply);
        console.debug(`client host: the transaction this host made is in block ${block || "the node's reply does not say"}`);
        // (The id is the maker's, of the bytes that were pushed: nothing is read out of the node's reply for it.)
        return { block, floor: block, answers: block ? answersOfPushReply(reply, transaction.actions.length) : undefined, id };
    }

    /** Why the vault did not sign a client plugin's transaction of `user`, as the failure the host that asked is handed. */
    private vaultDidNotSign(answer: VaultAnswer, user: string): Error {
        // THIS DEVICE CANNOT SIGN FOR THE ACCOUNT
        // (gofractally/psibase#2905). The note for the
        // sign-in page is left, as `sign` leaves it
        // (vault-locked.ts). WHO TAKES THE PERSON TO
        // THEIR PASSKEY IS NOT THIS FRAME'S TO SAY TO
        // THE PAGE ABOVE IT: nothing is posted to the
        // parent window here (`requestSignIn` is not
        // called: on the client-plugin channel nobody
        // heard it, and it carried the vault's request
        // to whatever page framed this one). The
        // failure carries a MARK (host/failure.ts
        // `markKeyNeeded`) for the host that asked: it
        // answers the page's call in its own sentence
        // and tells the dock on that page's channel
        // (host/host.ts), and the dock leads.
        if (answer.code === "locked") {
            noteVaultLocked(String(answer.detail?.account ?? user));
            // (A `needs-user` text never begins
            // "<app> <request>: ": the broker of client
            // plugins reads that shape as its own. The
            // sentence comes first; a field naming the
            // account, if one is ever added, goes
            // after it. host-submit.test.ts holds this.)
            return markKeyNeeded(
                new Error(`needs-user: ${user}'s vault is locked. Use your passkey to unlock it, then try again.`),
                "locked",
            );
        }
        if (answer.code === "no-key") {
            // The vault keeps no key the network takes
            // for the account (none, or one from before
            // its key was replaced elsewhere). `enter`:
            // the request of the vault's frame for its
            // own page, where the browser keeps the
            // vault apart under these pages; it goes
            // with the mark, to the dock's channel only.
            noteKeyMissing(user);
            // (As above: never "<app> <request>: ".)
            return markKeyNeeded(
                new Error(`needs-user: no key for ${user} is kept in this browser. Use your passkey to sign in to ${user} again, then try again.`),
                "no-key",
                enterRequestOf(answer),
            );
        }
        return new Error(`host: ${answer.message ?? "the vault did not sign"}`);
    }

    /** One GraphQL query of a service, with the user's token; undefined: the node did not answer it. */
    private ask: Ask = async (service, query) => {
        const token = this.getActiveQueryToken();
        const answer = await fetch(siblingUrl(null, service, "/graphql"), {
            method: "POST",
            headers: { "Content-Type": "application/graphql", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
            body: query,
        });
        return answer.ok ? answer.text() : undefined;
    };
    /** One prepared query of a service (its `/pql`), with the user's token, asked now; undefined: the node did not answer it. */
    private askPrepared: AskPrepared = async (service, request) => {
        const token = this.getActiveQueryToken();
        const answer = await fetch(siblingUrl(null, service, "/pql"), {
            method: "POST",
            cache: "no-store",
            headers: { "Content-Type": "application/x-pql", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
            body: request as BodyInit,
        });
        return answer.ok ? new Uint8Array(await answer.arrayBuffer()) : undefined;
    };

    // THE CHECK before a client plugin's transaction is signed here: the one
    // function of host/consent.ts (`checkSubmit` -> `checkHostTransaction`),
    // on the transaction's packed bytes, with the page's app as THIS frame
    // recorded it and with this origin's stores. Called by `hostSubmit`
    // before `start-tx`. (When signing moves to the vault's origin this is
    // what moves: the vault makes the same check on the bytes it signs.)
    // Rejects with why it is not signed; resolves to exactly what may be.
    // `page`: the page's app, its name with its number, as `hostSubmit` made them where it read the origin.
    // `shell`: set for the dock's page only (host/shell.ts): then `page` is the app its channel is the
    // view of, and the session that is checked, and asked of the key store, is the dock's own.
    // `own`: the user's keys as their vault said them ONCE, before the first round (`ownKeysOfSubmit`): a round is
    // inside the transaction's lock, where the vault is not waited for.
    private async checkHostSubmit(page: App, user: string, transaction: HostTransaction, shell?: string, own?: OwnKeys): Promise<Checked> {
        const [{ checkSubmit }, { readSession }, { browserEnv }, { readVerifiers }] = await Promise.all([
            import("./host/consent"),
            import("./host/session-reader"),
            import("./host/token-reader"),
            import("./host/verifiers"),
        ]);
        const chain = await chainIdPromise;
        const { ask, askPrepared } = this;
        // (The stores are asked by name: the page's is the pair's.)
        const app = page.name;
        return checkSubmit(transaction, page, user, {
            // Which verify services the page's app may name in evidence: the chain's word, read
            // here again (host/verifiers.ts). Asked only for a transaction that carries evidence.
            verifiers: (other) => readVerifiers(other, ask),
            enteredAs: async (other) => {
                // The page's own app: the key store's own answer. Another app (the one that keeps a
                // standing permission): its sealed record, read directly; unreadable is nobody.
                if (other === (shell ?? app))
                    return this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? undefined;
                const read = await readSession(other, chain, browserEnv());
                return read.ok ? (read.session.user ?? undefined) : undefined;
            },
            // The vault's answer of before the first round, for this user and this page's app and nobody else.
            ownKeys: async (u, other) => (u === user && other === app ? own : undefined),
            // The hashes a key's claim may carry, read by THIS round's check: what the round's push is held to.
            keyHashes: (u) => this.readKeyHashes(u, askPrepared),
            // The hash of the code an account named in evidence holds, read by THIS round's check and written into
            // the claim by the host alone (host/key-ids.ts `readCodeHash`: `setcode`'s row, and no flag asked).
            codeHash: async (account) => (await import("./host/key-ids")).readCodeHash(account, ask),
            // The person's switch "Background transactions" (host/background-store.ts), read here once more, for a
            // transaction no page asked for (host/consent.ts BACKGROUND). Loaded only for one.
            background: async (u, other) => u === user && (await (await import("./host/background-store")).idbBackground(indexedDB).get(chain, u, other))?.on === true,
        }, shell);
    }

    // THE USER'S OWN KEYS for the check of a transaction that ENDS IN A PUBLICATION (host/consent.ts, the publication
    // suffix), asked of the vault's frame as Supervisor's own `host`, for the account the transaction is signed as.
    // Asked only when the transaction ends in a suffix as the check finds one; undefined otherwise. A vault that
    // could not say answers its code (`unsaid`), and the check refuses: SHOWN to the person, not retried here. The
    // host adds a suffix only after this browser's vault said the keys (host/publications.ts), so that is a vault
    // that was locked or lost in the moment between.
    private async ownKeysOfSubmit(page: App, user: string, transaction: HostTransaction): Promise<OwnKeys | undefined> {
        // (Found by the check's own walk, `publicationSuffix`, of the same numbers: the two never read a suffix differently.)
        const { publicationSuffix } = await import("./host/consent");
        if (publicationSuffix(transaction.actions, page.number) === 0) return undefined;
        // (`ownKeysOf` reads the keys as the bytes the vault answers, to be compared with what the transaction publishes.)
        const { ownKeysOf } = await import("./host/app-keys");
        return ownKeysOf((request) => vaultRequest("host", "host", { ...request, account: user }), page.name);
    }

    // For host/frame.ts only: ONE transaction of `transaction.actions`, as
    // `user`, signed by the key store behind `transact` exactly as a legacy
    // plugin's actions are: by the vault (`sign`), which keeps the account's
    // key and is asked through the frame of it this page already has
    // (vault-client.ts). Each action is added as its own service's (the
    // broker of client plugins has already established that the plugin of
    // that service asked for it), BY ITS TWO NUMBERS: the service's and the
    // method's, as the transaction holds them and the check read them, by
    // `transact`'s entry for the supervisor alone (`addAction`). No name is
    // handed to `transact`, and no service is pushed on the call stack.
    //
    // WHAT IS CHECKED HERE, whatever the caller did: the page's app is read
    // from the calling window's origin (never from a message; where the
    // browser has no `location.ancestorOrigins`, as in Firefox, that origin
    // is the `event.origin` host/frame.ts recorded for the page's window);
    // then THE CHECK (`checkHostSubmit`) before `start-tx`; and when the
    // transaction is pushed, that it has exactly the checked actions
    // (`checkOutgoing`) and exactly the checked evidence after the key
    // store's own claim and proof: nothing is added after the check.
    //
    // THE SIGNATURE, AND ROUNDS. `transact` asks for the signature when the
    // transaction is complete and nothing has been sent; the vault can only
    // be asked by message, so `sign` cuts the call off there (a round that
    // ends in nothing sent), the vault is asked, and the transaction is
    // made again from the same actions with the signature there for it:
    // the plugins' clock stands still and their queries are answered as
    // the first time, so that the transaction made again is the one that
    // was signed (as `lockedEntry` does for a legacy plugin's call, with
    // its rule for a transaction that has grown too old meanwhile). A
    // vault that does not sign ends it: locked, the visitor is sent to
    // unlock it, as `sign` sends them; with no key for the account in this
    // browser, to log in to it again with its passkey (`needs-user`, both).
    // Why the checks still hold across rounds is written where the vault
    // is asked.
    //
    // Resolves when `finish-tx` returns (the node has the transaction in a
    // block); rejects with the plugin's or the node's reason, as text with
    // a kind (psibase_client_plugin::kind).
    //
    // `id`: THE TRANSACTION'S ID (32 bytes), where this host made the
    // transaction itself and so knows it (`hostMakesIt`). Absent where the
    // legacy `transact` plugin made it: the plugin does not say the id, and
    // none is read out of the node's reply or made up.
    hostSubmit(
        callerOrigin: string,
        user: string,
        given: HostTransaction,
    ): Promise<{ block: number; floor: number; answers?: Uint8Array[]; id?: Uint8Array }> {
        // The transaction as it was handed over, and no other: every round
        // is checked on this one object and adds from it only. It is this
        // function's own copy (the caller keeps its bytes) and is frozen.
        const transaction: HostTransaction = Object.freeze({
            ...given,
            actions: Object.freeze(
                given.actions.map((action) => Object.freeze({ ...action, data: action.data.slice() })),
            ) as unknown as HostTransaction["actions"],
            ...(given.evidence
                ? {
                      evidence: Object.freeze(
                          given.evidence.map((piece) => Object.freeze({ ...piece, claim: piece.claim.slice(), proof: piece.proof.slice() })),
                      ) as unknown as HostTransaction["evidence"],
                  }
                : {}),
        });
        const { actions } = transaction;
        const run = async () => {
            // The block the node said the transaction is in (0: it did not say), and the block the session reads from afterwards.
            // `answers`: what each of its actions answered in that block, in the transaction's order; absent: the node did not say.
            // (No id: this is the legacy plugin's road, which says none. The host's own road returns before it, with its id.)
            let applied: { block: number; floor: number; answers?: Uint8Array[] } = { block: 0, floor: 0 };
            try {
                await networkNamePromise;
                // The page this frame belongs to, as the browser says it
                // where it does (not from what the caller passed): the two
                // must agree.
                const parent = window.location.ancestorOrigins?.[0];
                if (parent !== undefined && parent !== callerOrigin)
                    throw new Error("host: the transaction is not from this frame's page");
                this.setParentOrigination(callerOrigin);
                // The app of the origin the supervisor recorded just now;
                // nothing below reads `callerOrigin` again.
                const originApp = this.parentOrigination?.app;
                assertTruthy(originApp, "Not an app of this network");
                // THE DOCK (host/shell.ts): a transaction that names the app it is for (`view`) is taken
                // only when the origin recorded just now is the dock's; then the check is made for that
                // app with the dock as the session (consent.ts, `shell`). From any other origin a
                // transaction that names a view is refused.
                // EACH OF THE TWO NAMES WITH ITS NUMBER, made here, where this frame reads them for itself (host/origin.ts
                // `appOf`): the origin's app, and the app the frame's word names as the view. WHETHER THE ORIGIN IS THE
                // DOCK'S IS A COMPARE OF NUMBERS (`shellOf`). A name that gives no number: the send is refused (an origin
                // with no number is not the dock's, and is no app's page).
                const { shellOf } = await import("./host/shell");
                const origin = appOf(originApp);
                const mark = origin && transaction.view !== undefined ? shellOf(origin) : undefined;
                if (transaction.view !== undefined && !mark)
                    throw new Error("host: only the dock speaks for an app it names");
                const shell = mark?.name;
                const page = transaction.view === undefined ? origin : appOf(transaction.view);
                if (!page) throw new Error("host: the page that asked is not an app's");
                // (The page's app by its name: for the stack, the log's line and the words.)
                const app = page.name;
                // Refused before any plugin is loaded: an empty list, and
                // what needs the user's confirmation (nothing here asks).
                if (actions.length === 0) throw new Error("host: a transaction with no action");
                if (transaction.confirm) throw new Error("declined: this needs your confirmation, which this client cannot ask for yet");
                const { whyNotSigned, signerOutOfBounds, signerClaim } = await import("./host/consent");
                // (Before the rounds and outside their lock: see `checkHostSubmit`.)
                const own = await this.ownKeysOfSubmit(page, user, transaction);
                await this.preload([pluginId("transact", "plugin")]);
                await this.plugins.instantiateAll();
                // From here until this submit is over, every round of it
                // and the wait for the vault between them: what is pushed
                // is compared with what the round that pushes it was
                // allowed (`checked`: nothing passes before a round's
                // check has answered). Cleared in the outer `finally` and
                // nowhere else.
                let checked: Checked | undefined;
                const guard = (this.hostTx = {
                    seen: 0,
                    passed: 0,
                    block: 0,
                    floor: 0,
                    actions: actions.length,
                    answers: undefined as Uint8Array[] | undefined,
                    left: false,
                    sentFor: {
                        ...(shell !== undefined && shell !== app ? { app, shell } : { app }),
                        ...(transaction.background ? { background: true as const, words: transaction.background.words } : {}),
                    },
                    made: [],
                    why: (signed, made) => {
                        const NOT_CHECKED = "the transaction about to be sent is not the one that was checked";
                        // (Nothing passes before a round's check has answered.)
                        if (checked === undefined) return NOT_CHECKED;
                        try {
                            // What leaves is what was checked, AND it is signed for the head this signing read
                            // (host/signing-head.ts): its header names the head's block, its claims have a budget,
                            // what the key store signed is the hash for that block and this transaction, and its
                            // signature did not come later than it can live. A transaction whose signing read no
                            // head (its signer never asked for it inside `finish-tx`) is signed for none, and
                            // does not leave.
                            const held = this.signing?.held();
                            return whyNotSigned(signed, checked, made) ?? (held ? whyNotForHead(signed, made, held.head, held.sinceMs) : NO_HEAD_READ);
                        } catch {
                            return NOT_CHECKED;
                        }
                    },
                });
                this.vaultAnswers.clear();
                this.keyStoreWork.clear();
                // WHO MAKES THE TRANSACTION. For an account that signs with one key its record holds, or with none,
                // THE HOST ITSELF (host/host-makes.ts): from the list it checked, for the head it reads, with the
                // vault signing the 32 bytes that stand for it. No plugin is between the check and the signature, and
                // nothing below this runs for it. An account that signs any other way is its auth service's plugin's
                // to sign for, through the legacy `transact` plugin and the door, as before.
                const how = await this.readSigner(user, this.ask, this.askPrepared);
                if (how.is !== "other") return await this.hostMakesIt(page, user, transaction, shell, own, how, guard);
                // ONE SIGNING: its head is read where `finish-tx` first asks for it, which in every round is after
                // that round's check has answered (the check is the first thing a round does, `finish-tx` the
                // last), and is held for every round that follows.
                this.beginSigning();
                let heldAt = Date.now();
                let remade = 0;
                // Whether the transaction was signed again for its sequence (`signedElsewhere`): once.
                let resigned = false;
                holdPluginClock(heldAt);
                for (let round = 0; ; ++round) {
                    beginQueryRound(round > 0);
                    try {
                        await withTransactionLock(async () => {
                            this.context = this.getCallContext();
                            const current = this.supervisorCall(
                                getCallArgs("host", "accounts", "api", "get-current-user", []),
                            );
                            if (current !== user)
                                throw new Error(`not-signed-in: this app is no longer entered as ${user}`);
                            // THE CHECK, before anything is started: in
                            // every round, on the one transaction.
                            // What is about ONE PUSH is per round and is
                            // reset here, where a round begins: `checked`
                            // (what the door compares the round's push
                            // with) and what is read of the push's reply
                            // (`block`, `floor`: `pushAnswered`), and the
                            // signatures the key store handed over
                            // (`made`: `sign`). So a
                            // transaction made again after a slow
                            // signature carries nothing of the round
                            // before; and since only the last round
                            // pushes, "the one checked push" and its reply
                            // are that round's. The counts `seen` and
                            // `passed` are the submit's.
                            checked = undefined;
                            guard.block = 0;
                            guard.floor = 0;
                            guard.made.length = 0;
                            checked = await this.checkHostSubmit(page, user, transaction, shell, own);
                            // EVIDENCE (the plugin's `submit_with`): the legacy `transact` plugin, which signs here, takes
                            // less than the contract allows (one proof 262,144 bytes; claims and proofs together
                            // 1,048,576: its `add-evidence`). More is refused HERE in the host's words, before the
                            // transaction is started; and it is the CHECKED copies that are measured, as it is they
                            // that are added below: nothing reads `transaction.evidence` after the check.
                            const evidence = checked.evidence;
                            const tooMuch = signerOutOfBounds(evidence);
                            if (tooMuch) throw new Error(`host: evidence: ${tooMuch}`);
                            const startTx = () =>
                                this.supervisorCall(getCallArgs("transact", "admin", "admin", "start-tx", []));
                            // What the plugins write to their storage in
                            // this round is written when the round is
                            // over, and not at all if the round is cut off
                            // for the signature and made again.
                            beginRoundWrites();
                            startTx();
                            // `finished`: finish-tx was reached (it may still fail). Until then, what was added is emptied below.
                            let finished = false;
                            let asking = false;
                            try {
                                // (Each by its two numbers, as it was checked: `addAction`. No name is handed to the plugin.)
                                for (const action of actions) this.addAction(action);
                                // The CHECKED evidence, piece by piece in its order, under the page's app's name: the
                                // legacy plugin puts each claim after the key's own and each proof after the signature
                                // (`add-evidence`). What leaves is compared with the same list (`whyNotSigned`).
                                // ONLY THE HOST WRITES THE HASH: the plugin is handed the 32 bytes this round's check
                                // read for the piece's account (`signerClaim`), and no name.
                                for (const piece of evidence) {
                                    this.context.stack.push(app, "client-plugin");
                                    try {
                                        this.call(
                                            getCallArgs("transact", "plugin", "api", "add-evidence", [
                                                signerClaim(piece),
                                                piece.proof,
                                            ]),
                                        );
                                    } finally {
                                        this.context.stack.pop();
                                    }
                                }
                                // (Set before the call: once finish-tx is entered the legacy plugin has taken the
                                // actions and empties them itself, also when it fails; only an add that failed leaves
                                // an open transaction for this to empty.)
                                finished = true;
                                this.finishTx();
                                // finish-tx returned as if all went well: then exactly ONE transaction passed the
                                // door (`checkOutgoing`) in the whole submit, the checked one. None (the plugin sent
                                // nothing, or sent it by a path the door does not see), or one that was refused there
                                // and the refusal swallowed: this is not success, whatever the plugin answered.
                                if (guard.seen !== 1 || guard.passed !== 1) throw new Error("host: the transaction was not sent through the checked door");
                                applied = { block: guard.block, floor: guard.floor, answers: guard.answers };
                            } catch (e) {
                                asking = e instanceof VaultSignal;
                                throw e;
                            } finally {
                                if (asking) abandonRoundWrites();
                                else commitRoundWrites();
                                // An action could not be added: what was added is
                                // ABANDONED here, not left for a later call. (A
                                // later call would discard it too, since every
                                // call begins with `start-tx`, which empties the
                                // open transaction; this does not rely on that.)
                                if (!finished) {
                                    try {
                                        startTx();
                                    } catch (e) {
                                        console.error("Supervisor: an unfinished transaction could not be emptied:", e);
                                    }
                                }
                            }
                        });
                        break;
                    } catch (e) {
                        // THE NODE REFUSED IT FOR ITS SEQUENCE, and it was
                        // not applied (`signedElsewhere`): the submit
                        // starts over, once, as if it had just been asked.
                        // The one push of the first signing passed the
                        // door, was answered with the refusal, and is
                        // over; the counts begin again, so that what is
                        // required of the second signing is what was
                        // required of the first: exactly one push, the
                        // checked one. Everything else of the submit's
                        // state is per round already and is reset where
                        // the round begins. `hostTx` stays set throughout:
                        // nothing else runs in between.
                        if (!resigned && signedElsewhere(e) && guard.seen === 1 && guard.passed === 1) {
                            resigned = true;
                            console.debug("client host: the transaction's sequence was used by one signed elsewhere; it is signed again with the next");
                            guard.seen = 0;
                            guard.passed = 0;
                            remade = 0;
                            round = -1;
                            this.vaultAnswers.clear();
                            // (A new signing: the chain's head is read once more for it.)
                            this.beginSigning();
                            heldAt = Date.now();
                            holdPluginClock(heldAt);
                            this.plugins.disposeAll();
                            this.context = undefined;
                            await this.plugins.instantiateAll();
                            continue;
                        }
                        // The one thing the vault is asked here: the
                        // transaction's signature, once it is complete.
                        const signature =
                            e instanceof VaultSignal && (e.request as { op?: string })?.op === "ks/sign";
                        if (!signature || round >= MAX_REMADE + 1) throw e;
                        // A round that was cut off for the signature has
                        // sent nothing: the signature comes before the push.
                        if (guard.seen !== 0) throw new Error("host: a transaction was sent before it was signed");
                        // THE LOCK IS RELEASED HERE, while the vault is
                        // asked (it answers by message; the lock cannot be
                        // held across that wait). Head's argument that the
                        // push cannot be raced was "check, start-tx, the
                        // adds and finish-tx are one entry inside the lock,
                        // synchronous to the push". With rounds it is this:
                        //
                        // (a) ONE STATE FOR THE WHOLE SUBMIT. `hostTx` was
                        //     set before the first round's check and is
                        //     cleared only in the `finally` at the end of
                        //     this function. So while the vault is asked
                        //     the door (`checkOutgoing`) stays armed; `seen` and
                        //     `passed` count over all rounds. A round that
                        //     is cut off has pushed nothing (checked just
                        //     above), so "exactly one push, and it passed"
                        //     is still what is required at the end.
                        // (b) NOTHING RUNS BETWEEN ROUNDS. This whole
                        //     function body is one entry of `entryQueue`,
                        //     the wait below included. A legacy page's
                        //     call, the identity
                        //     questions and another `hostSubmit` are
                        //     entries of that queue always. A page's
                        //     preload and getJson are not (they are on the
                        //     load path and overlap a first call, as on
                        //     head), EXCEPT while `hostTx` is set: then
                        //     they queue too (`behindHostTransaction`). So
                        //     whatever is issued while this transaction is
                        //     open waits for it to finish or fail; none
                        //     runs between two of its rounds
                        //     (host-submit.test.ts holds this). A preload
                        //     that was already running when the
                        //     transaction opened is as on head: it adds
                        //     nothing to a transaction, and what it could
                        //     disturb is this call's context, which fails
                        //     the submit and sends nothing. The Web Lock,
                        //     which the rounds take and give back, is what
                        //     keeps other tabs and frames of this origin
                        //     out of a round; they have their own
                        //     supervisor, plugins and `hostTx`.
                        // (c) EVERY ROUND IS CHECKED, ON THE SAME THING.
                        //     `checkHostSubmit` runs at the start of each
                        //     round on `transaction`, which is this
                        //     function's own frozen copy, and each round's
                        //     adds come from that object and nowhere else.
                        //     What the door compares a push with is what
                        //     the round that pushes it was allowed.
                        // (d) THE COMPARISON AT THE PUSH IS THE BACKSTOP,
                        //     unchanged. The vault signs a DIGEST: the
                        //     transaction it stands for is seen here only
                        //     packed, when `finish-tx` hands it over to be
                        //     sent. So anything a round added that the
                        //     check did not see (a sender hook, a latch)
                        //     is caught at the door, and the
                        //     signature of a transaction that fails the
                        //     comparison is never sent. That a signature
                        //     for it exists at all, for a moment, in this
                        //     frame, ends when this host packs the
                        //     transaction itself from the actions it
                        //     checked (the vault still signs a hash, and
                        //     is never shown a transaction). Until then
                        //     the comparison at the push must stand.
                        await Promise.all(this.keyStoreWork.values());
                        const answer = await vaultRequest(e.service, e.account, e.request);
                        if (!answer.ok) throw this.vaultDidNotSign(answer, user);
                        // The signature is kept under the digest it is
                        // of: it is used only by a round that makes the
                        // same transaction.
                        this.vaultAnswers.set(e.key, answer);
                        if (remade < MAX_REMADE && Date.now() - heldAt > STALE_SIGNATURE_MS) {
                            // Too old to be sure of being sent in time
                            // (STALE_SIGNATURE_MS): made anew with the
                            // time as it is now. A transaction with no
                            // time of this computer in it (every one a
                            // page sends: see MAX_REMADE) is the same
                            // bytes and has its signature; one that
                            // differs is signed again.
                            remade += 1;
                            heldAt = Date.now();
                            holdPluginClock(heldAt);
                        }
                        // The plugins were stopped part way: they start afresh.
                        this.plugins.disposeAll();
                        this.context = undefined;
                        await this.plugins.instantiateAll();
                    }
                }
            } catch (e) {
                // WHETHER THE SIGNED TRANSACTION LEFT FOR THE NODE before this failure (a push passed the door,
                // `checkOutgoing`): said on the failure itself (host/failure.ts `markSent`), for the host that asked.
                // A background transaction that was sent and not applied is told to the person; one that was
                // refused before it was sent is not (host/host.ts `toldOf`). The failure's text is as it was.
                const sent = <T>(failed: T): T => (this.hostTx?.left === true ? markSent(failed) : failed);
                if (e instanceof PromptSignal)
                    throw sent(new Error("needs-user: this needs a question the supervisor cannot ask from here"));
                const err = getRecoverableError(e);
                if (err) {
                    // The chain's refusal crosses to the client plugin as
                    // one text, `chain: <the service's words>`. Which
                    // action failed and its bytes stay on the error
                    // (`refusal`) for a host that wants to say the step.
                    const failed = new Error(`chain: ${failureWords(err)}`);
                    const refusal = getPushRefusal(err);
                    if (refusal) (failed as Error & { refusal?: Refusal }).refusal = refusal;
                    throw sent(failed);
                }
                throw sent(e);
            } finally {
                this.hostTx = undefined;
                this.signing = undefined;
                holdPluginClock(undefined);
                endQueryRounds();
                this.vaultAnswers.clear();
                this.transientKeys.clear();
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
            return applied;
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // This is an entrypoint for apps to call into plugins.
    async entry(
        callerOrigin: string,
        id: string,
        args: QualifiedFunctionCallArgs,
        atLeast?: number,
    ): Promise<any> {
        // When the page began to wait: the call may wait its turn first.
        const since = performance.now();
        const run = async () => {
            // A call that has not finished after a while is very likely
            // waiting on something that will never arrive. It can only hold
            // up this tab, and this says what it is.
            const slow = (this.slowTimer = window.setTimeout(
                () =>
                    console.error(
                        `Supervisor: the call ${args.service}:${args.plugin}/${args.intf ?? ""}.${args.method} from ${callerOrigin} has not finished after 30 s; later calls from this tab wait for it.`,
                    ),
                30_000,
            ));
            try {
                await this.seedFromVault(callerOrigin).catch(() => undefined);
                // A PAGE OF AN APP THE DOCK SHOWS: is that app used in a role just now? (The dock's word, asked for
                // each call: host/roles-submit.ts. Not under the dock: nobody is asked.)
                const app = serviceFromOrigin(callerOrigin);
                const refuse = (words: string) => window.parent.postMessage(buildFunctionCallResponse(id, new PluginErrorObject({ service: "host", plugin: "roles" }, words)), callerOrigin);
                const role = app && app !== DOCK_APP && underDock() ? await (await import("./host/roles-submit")).roleForCall(app, refuse) : ({ role: "none" } as const);
                if (!role) return;
                this.roleCapture = role.role === "role" ? { actions: [], as: role.as } : undefined;
                this.legacyTold = role.role === "role" ? { as: role.as } : undefined;
                // THE PAGE'S FLOOR (common-lib read-floor.ts: the block of the last event its plugin told it): what this
                // call's plugins read is asked of that block or after. A page's own number, for its own call only.
                this.readAtLeast = entryFloor(atLeast);
                try {
                    await this.lockedEntry(callerOrigin, id, args, since);
                } finally {
                    this.readAtLeast = undefined;
                    this.legacyTold = undefined;
                    this.roleCapture = undefined;
                }
            } finally {
                window.clearTimeout(slow);
            }
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    private async lockedEntry(
        callerOrigin: string,
        id: string,
        args: QualifiedFunctionCallArgs,
        since: number,
    ): Promise<any> {
        try {
            // The page is told what it is waiting for (progress.ts). (Not for this frame's own
            // call, `seedFromVault`: no page asked for it and there is nobody to tell.)
            if (!id.startsWith(OWN_CALL)) progressFor(callerOrigin, since);
            await networkNamePromise;
            this.setParentOrigination(callerOrigin);

            // This is the time-intensive step. It includes: downloading, parsing, and transpiling the
            //   each plugin component. Everything needed to prepare for instantiation and execution.
            // UIs can use `preloadPlugins` to decouple this task from the actual call to the plugin.
            await this.preload([
                {
                    service: args.service,
                    plugin: args.plugin,
                },
            ]);

            await this.plugins.instantiateAll();

            // From here the plugins hold the thread until the call is
            // made or cut off: the page is told what comes first.
            await aboutTo({ step: "asking", service: args.service });

            // The origin-wide lock covers the transaction context and
            // nothing else. Everything inside is synchronous, so the lock
            // cannot be held across a wait: a tab whose plugins never finish
            // loading (above) never takes it, and cannot stop another tab.
            //
            // A call that asks the vault for something is cut off at the
            // question (VaultSignal), the vault is asked outside the lock,
            // and the call is made again from the start with the answer
            // there for it. What a plugin did before the question is done
            // again, as after a prompt; a plugin that uses the vault asks
            // early and asks for everything at once.
            //
            // A transaction's signature is such a question (`sign`), asked
            // when the transaction is complete and before it is sent. So
            // that the transaction built again is the one that was signed,
            // the plugins' clock stands still for the call and its queries
            // are answered as they were the first time. Nothing has been
            // sent when the question is asked, so nothing is sent twice.
            this.vaultAnswers.clear();
            this.keyStoreWork.clear();
            // ONE SIGNING for the call's transaction, if it makes one: its head is read where `finish-tx` first
            // asks for it and held for the rounds that follow (see `signing`).
            this.beginSigning();
            const began = performance.now();
            let asked = 0;
            let waited = 0;
            let heldAt = Date.now();
            let remade = 0;
            // Whether the call was made again for its transaction's sequence (`signedElsewhere`): once.
            let resigned = false;
            holdPluginClock(heldAt);
            let result: any;
            let lastRound = began;
            for (let round = 0; ; ++round) {
                beginQueryRound(round > 0);
                lastRound = performance.now();
                try {
                    result = await withTransactionLock(async () => {
                        this.context = this.getCallContext();
                        // What the plugins write to their storage in this
                        // round is written when the round is over, and not
                        // at all if the round is cut off to be made again.
                        beginRoundWrites();
                        try {
                            // Starts the tx context.
                            this.supervisorCall(
                                getCallArgs("transact", "admin", "admin", "start-tx", []),
                            );

                            // Make a *synchronous* call into the plugin. It can be fully synchronous since everything was
                            //   preloaded.
                            // (A SEND AT THE BOTTOM OF AN UNWIND, `rolesSend`: the actions are added, each by its two numbers: `addAction`.)
                            if (this.roleCapture) this.roleCapture.actions = [];
                            const result = this.rolesSending ? this.rolesAdd(this.rolesSending) : this.call(args);
                            if (this.roleCapture) this.roleCapture.result = result;

                            // Closes the current tx context. If actions were added, tx is submitted.
                            const txResult = this.finishTx();
                            if (txResult !== null && txResult !== undefined) {
                                console.warn(txResult);
                            }
                            commitRoundWrites();
                            return result;
                        } catch (e) {
                            if (e instanceof VaultSignal && round < MAX_VAULT_ROUNDS) abandonRoundWrites();
                            else commitRoundWrites();
                            throw e;
                        }
                    });
                    break;
                } catch (e) {
                    // The node refused the call's transaction for its
                    // sequence, and it was not applied (`signedElsewhere`):
                    // the call is made again, once, as a new call. Its
                    // queries are asked again and its transaction has the
                    // next sequence. (What the plugins wrote outside the
                    // transaction is written, as after any call that
                    // failed; what they wrote inside it was dropped.)
                    if (!resigned && signedElsewhere(e)) {
                        resigned = true;
                        console.debug("Supervisor: the transaction's sequence was used by one signed elsewhere; the call is made again with the next");
                        remade = 0;
                        round = -1;
                        this.vaultAnswers.clear();
                        // (A new signing: the chain's head is read once more for it.)
                        this.beginSigning();
                        heldAt = Date.now();
                        holdPluginClock(heldAt);
                        this.plugins.disposeAll();
                        this.context = undefined;
                        await this.plugins.instantiateAll();
                        continue;
                    }
                    if (!(e instanceof VaultSignal) || round >= MAX_VAULT_ROUNDS) throw e;
                    const asking = performance.now();
                    // What the call handed to the key store is there
                    // before anything is asked of it.
                    await Promise.all(this.keyStoreWork.values());
                    waitingOn({ step: "vault" });
                        const answer = await vaultRequest(e.service, e.account, e.request);
                    waitingOn({ step: "asking", service: args.service });
                    const took = performance.now() - asking;
                    asked += 1;
                    waited += took;
                    const signature = (e.request as { op?: string })?.op === "ks/sign";
                    // An answer is kept under what was asked (a signature:
                    // under the digest it is of), so it is used only by a
                    // round that asks the same.
                    this.vaultAnswers.set(e.key, answer);
                    if (
                        signature &&
                        answer.ok &&
                        remade < MAX_REMADE &&
                        Date.now() - heldAt > STALE_SIGNATURE_MS
                    ) {
                        // What was signed is too old to be sure of being
                        // sent in time (see STALE_SIGNATURE_MS): it is made
                        // anew with the time as it is now. A page's
                        // transaction has no time of this computer in it
                        // (see MAX_REMADE): it is the same bytes and has
                        // its signature. A login differs and is signed
                        // again. The queries are not asked again: the
                        // answers of the first run stand.
                        remade += 1;
                        heldAt = Date.now();
                        holdPluginClock(heldAt);
                    }
                    // The plugins were stopped part way: they start afresh.
                    this.plugins.disposeAll();
                    this.context = undefined;
                    await this.plugins.instantiateAll();
                }
            }

            if (asked) {
                console.debug(
                    `Supervisor: ${args.service}:${args.plugin}/${args.intf ?? ""}.${args.method} asked the vault ${asked} time(s): ${Math.round(performance.now() - began)} ms in all, ${Math.round(waited)} ms of it waiting for the vault, ${Math.round(performance.now() - lastRound)} ms in the run that went through`,
                );
            }
            // Send plugin result to parent window
            this.replyToParent(id, result);
        } catch (e) {
            let result: any;
            const capture = this.roleCapture;
            if (capture?.stopped) {
                // THE CALL'S TRANSACTION WAS STOPPED BECAUSE A ROLE IS IN USE: the dock unwinds what the plugins added,
                // and the page is answered by how that ended (the call's own answer, or why nothing was sent).
                this.roleCapture = undefined;
                // (What follows waits for THE PERSON, at the dock's window: it is not a call that hangs.)
                window.clearTimeout(this.slowTimer);
                const { handToDock } = await import("./host/roles-submit");
                const said = await handToDock(serviceFromOrigin(callerOrigin) ?? "", capture.actions, capture.as).catch((x: unknown) => ({ sent: false as const, message: String((x as Error)?.message ?? x) }));
                // (A send that became a proposal is NOT answered as done: roles-submit.ts `callAnswer`, kind "proposed".)
                result = said.sent ? capture.result : new PluginErrorObject({ service: "host", plugin: "roles" }, said.message);
            } else if (e instanceof PromptSignal && e.kind === "prompt") {
                result = new RedirectErrorObject(
                    { service: "host", plugin: "prompt" },
                    "user_prompt_request",
                );
            } else if (
                e instanceof PromptSignal &&
                e.kind === "embedded-error"
            ) {
                result = new PluginErrorObject(
                    { service: "host", plugin: "prompt" },
                    "Cannot prompt in embedded mode",
                );
            } else if (
                e instanceof PromptSignal &&
                e.kind === "preload-error"
            ) {
                result = new PluginErrorObject(
                    { service: "host", plugin: "prompt" },
                    "Cannot trigger user prompt during plugin preload",
                );
            } else {
                const err = getRecoverableError(e);
                result = err
                    ? new PluginErrorObject(err.producer, failureWords(err), getPushRefusal(err))
                    : e;
            }
            this.replyToParent(id, result);
        } finally {
            progressOver();
            this.signing = undefined;
            holdPluginClock(undefined);
            endQueryRounds();
            this.vaultAnswers.clear();
            this.transientKeys.clear();
            // What was handed to the key store is there before the page is
            // told the call is over (its next call may sign with it).
            await Promise.all(this.keyStoreWork.values()).catch(() => undefined);
            this.keyStoreWork.clear();
            this.plugins.disposeAll();
            this.cleanupSessionState();
        }
    }
}
