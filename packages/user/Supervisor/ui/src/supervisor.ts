import {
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
import type { HttpRequest, HttpResponse } from "./host-interface";
import { CallContext } from "./call-context";
import { getClientKeyBytes } from "./client-key";
import {
    KNOWS_EVERY_USER,
    NeedsUser,
    NotAllowed,
    PERMISSIONS_SERVICE,
    type PageTurn,
    UNAUTHORIZED_CODE,
    VIEW_INTERFACE,
    VIEW_PLUGIN,
    withStorageMark,
} from "./live/home-page";
import { loadGuestSession } from "./guest-session";
import { type OwnEventsIdentity, ownEventsTokenIs } from "./own-events";
import { getRecoverableError } from "./plugin/errors";
import { PluginLoader } from "./plugin/plugin-loader";
import { Plugins } from "./plugin/plugins";
import { warm } from "./plugin/prefetch";
import { getServiceMap } from "./plugin/service-context";
import { withTransactionLock } from "./transaction-lock";
import {
    OriginationData,
    assert,
    chainIdPromise,
    isEmbedded,
    networkName,
    networkNamePromise,
    serviceFromOrigin,
    setQueryToken,
} from "./utils";

const rootDomain = siblingUrl();

/** Bytes as a plugin hands them over (a byte array; a binary string in older bindings) as a COPY; anything else: none. */
const bytesOf = (val: unknown): Uint8Array =>
    val instanceof Uint8Array ? val.slice() : typeof val === "string" ? Uint8Array.from(val, (c) => c.charCodeAt(0) & 0xff) : new Uint8Array(0);

// System plugins are always loaded, even if they are not used
//   in a given call context.

const systemPlugins: Array<QualifiedPluginId> = [
    pluginId("accounts", "plugin"),
    pluginId("accounts", "query"),
    pluginId("host", "accounts"),
    pluginId("host", "auth"),
    pluginId("host", "prompt"),
    pluginId("transact", "plugin"),
    pluginId("transact", "admin"),
    pluginId("clientdata", "plugin"),
    pluginId("webcrypto", "plugin"),
];

// The homepage is served from the network name's subdomain, but its plugins are
//   registered (e.g. in dyn-ld) under the "homepage" service.
const toHomepageAlias = async <T extends { service: string }>(
    id: T,
): Promise<T> => {
    const network = await networkNamePromise;
    return network && id.service === network
        ? { ...id, service: "homepage" }
        : id;
};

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

// The supervisor facilitates all communication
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

        const service = serviceFromOrigin(callerOrigin);

        if (service === networkName) {
            this.parentOrigination = {
                app: "homepage",
                origin: callerOrigin,
            };
        } else {
            this.parentOrigination = {
                app: service,
                origin: callerOrigin,
            };
        }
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
            warm(this.parentOrigination?.app ?? "supervisor", getServiceMap);
            await chainIdPromise;

            if (plugins.length === 0) {
                return;
            }

            // Phase 0: Loads systemPlugins, including those needed to get current user, i.e., host:accounts, host:auth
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
            const auth_services: string[] = this.supervisorCall(
                getCallArgs(
                    "accounts",
                    "plugin",
                    "admin",
                    "get-auth-services",
                    [],
                ),
            );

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

    private replyToParent(id: string, result: any) {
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

    getServiceStack(): string[] {
        assertTruthy(this.context, "Uninitialized call context");
        return this.context.stack.export();
    }

    importKey(privateKey: string): string {
        // future: call out to SubtleCrypto
        // future: store privateKey, indexed by pubKey
        return this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "import-key", [
                privateKey,
            ]),
        );
    }

    importKeyTransient(privateKey: string): string {
        return this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "import-key-transient", [
                privateKey,
            ]),
        );
    }

    deleteKey(publicKey: Uint8Array): void {
        this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "delete-key", [
                publicKey,
            ]),
        );
    }

    signExplicit(msg: Uint8Array, privateKey: string): Uint8Array {
        // future: call out to SubtleCrypto
        return this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "sign-explicit", [
                msg,
                privateKey,
            ]),
        );
    }

    sign(msg: Uint8Array, publicKey: string): Uint8Array {
        // future: call out to SubtleCrypto
        const signature = this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "sign", [msg, publicKey]),
        );
        // A CLIENT PLUGIN'S TRANSACTION (hostSubmit): every signature of
        // the legacy path is made here (host:crypto's `sign` is this
        // function), so the frame KNOWS the key the key store signed with
        // and the signature it made. Both are kept (copies) for the door,
        // which requires the leading claim to be that key and the first
        // proof to be that signature (consent.ts `whyNotSigned`). With no
        // such transaction open (always, for a legacy page) this is one
        // comparison and nothing else.
        const guard = this.hostTx;
        if (guard) guard.made.push({ key: bytesOf(publicKey), signature: bytesOf(signature) });
        return signature;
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
        // A CLIENT PLUGIN'S TRANSACTION (hostSubmit): nothing is added to
        // it after the check. The legacy `finish-tx` asks the legacy
        // resource plugin to add a refill of fuel; for these transactions
        // the fuel was added before the check, by the host's broker (its
        // prefix), so this is answered "nothing to add" and the plugin is
        // not called. ONLY for these: `hostTx` is set from just before
        // `start-tx` of a `hostSubmit` to its end and at no other time, so
        // a legacy page's transaction is refilled exactly as before
        // (host-submit.test.ts). (Whatever else were added is caught where the
        // transaction leaves: `checkOutgoing`.)
        //
        // THE NAME. The legacy `transact` plugin imports
        // `virtual-server:plugin/transact`; the SERVICE such a call names
        // is what that namespace maps to on this network (the account
        // whose site holds the plugin: `vserver`), not the namespace. The
        // first form of this line compared with the namespace and never
        // matched on a real chain: the refill was appended, and only the
        // comparison where the transaction leaves stopped it (every
        // transaction of an account with a refill due was refused). Both
        // names are answered, and e2e/client-host.mjs holds it to a billed
        // chain.
        if (this.hostTx && (service === "vserver" || service === "virtual-server") && intf === "transact" && method === "auto-fill-gas-tank")
            return undefined;
        const p = this.plugins.getAssertPlugin({ service, plugin });

        this.context.stack.push(args.service, toString(args));
        let ret: any;
        try {
            ret = p.call(intf, method, params);
        } finally {
            this.context.stack.pop();
        }

        return ret;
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
    async getJson(callerOrigin: string, id: string, plugin: QualifiedPluginId) {
        try {
            await networkNamePromise;
            plugin = await toHomepageAlias(plugin);
            this.setParentOrigination(callerOrigin);
            await this.preload([plugin]);
            const json = this.plugins.getPlugin(plugin).plugin.getJson();
            this.replyToParent(id, json);
        } catch (e) {
            this.replyToParent(id, e);
        } finally {
            this.plugins.disposeAll();
            this.cleanupSessionState();
        }
    }

    // This is an entrypoint for apps to preload plugins.
    // Intended to be used on pageload to prepare the plugins that an app requires,
    //   which accelerates the responsiveness of the plugins for subsequent calls.
    async preloadPlugins(
        callerOrigin: string,
        id: string,
        plugins: QualifiedPluginId[],
    ) {
        let result: unknown = null;
        try {
            await networkNamePromise;
            this.setParentOrigination(callerOrigin);
            await this.preload(await Promise.all(plugins.map(toHomepageAlias)));
        } catch (e) {
            result = e;
        } finally {
            this.plugins.disposeAll();
            this.replyToParent(id, result);
            this.cleanupSessionState();
        }
    }

    // Calls from this tab run one at a time: the loader and the call context
    // belong to the tab and are not re-entrant.
    private entryQueue: Promise<unknown> = Promise.resolve();

    // STOPGAP (#2311 phase 4), for own-events.ts only: the app the calling
    // page belongs to and the signed-in user's query token for it. It takes
    // its turn like a plugin call, because finding the token is one.
    ownEventsIdentity(callerOrigin: string): Promise<OwnEventsIdentity> {
        const run = async () => {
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

    // For host/frame.ts only (the host of client plugins): who the calling
    // page's app is entered as, and their query token for it. Like
    // `ownEventsIdentity`, it takes its turn and loads `host:auth`; the
    // host remembers the answer so that it is not asked on every page load.
    hostIdentity(callerOrigin: string): Promise<{ user: string | undefined; token: string | undefined }> {
        const run = async () => {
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

    // The client plugin's transaction being signed, if one is: what the check
    // allowed, and how many transactions have left for it (one may).
    // `seen`: pushes that reached the door; `passed`: those let through.
    // `block`: the block the node said the pushed transaction is in (0: it did not say).
    // `floor`: the block below which the session then reads nothing (`block`, or the reply's stamp where no block is named).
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
          }
        | undefined;

    // The node's answer to a request a plugin made (plugin/plugin-host.ts),
    // for one thing only: while a client plugin's transaction is being
    // signed, the block its push was applied in, which the plugin that
    // submitted is told (`Applied.block`) and below which the host then
    // reads nothing. The block is the NODE'S OWN WORD or it is not said:
    //   - `Psibase-In-Block` is there: that block. (The node names it on
    //     the reply it sends from inside the applied transaction's
    //     callback, which is the reply to `wait_for=applied`, which
    //     `checkOutgoing` asks for.)
    //   - it is absent: NO block is named (a block is never guessed: not
    //     "the reply's stamp + 1", which holds only for a reply sent from
    //     inside the transaction's block and is wrong for any other), and
    //     the session's floor is the reply's stamp: the write is in the
    //     state as of that block.
    // Like `checkOutgoing`, with no host
    // transaction open this is one comparison and a return, and must stay
    // so: it is on the path of every legacy plugin's request.
    pushAnswered(req: HttpRequest, response: HttpResponse): void {
        const guard = this.hostTx;
        if (!guard) return;
        try {
            if (response.status !== 200 || !new URL(req.uri, window.location.href).pathname.endsWith("/push_transaction")) return;
            const header = (name: string) => {
                const text = response.headers.find(({ key }) => key.toLowerCase() === name)?.value ?? "";
                const number = /^[0-9]{1,10}$/.test(text.trim()) ? Number(text.trim()) : 0;
                return number > 0 && number <= 0xffffffff ? number : 0;
            };
            const inBlock = header("psibase-in-block");
            const stamp = header("psibase-block");
            guard.block = inBlock;
            guard.floor = inBlock || stamp;
            // (Said once per transaction, for whoever looks: which of the node's words it was.)
            const source = inBlock
                ? "Psibase-In-Block"
                : stamp
                  ? "none: the node named no block; the session reads from the reply's Psibase-Block"
                  : "no header of the reply was readable";
            console.debug(`client host: the pushed transaction's block is ${guard.block || "not said"} (${source})`);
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
    // `transact` plugin packs, has the key store sign and pushes inside ONE
    // synchronous call (`finish-tx`); this frame sees the packed bytes
    // only when that call hands them to be sent. So the comparison is
    // AFTER the signature is made and BEFORE the push: the signature of a
    // transaction that differs exists for a moment in this frame's memory
    // and is dropped with it; it is given to nobody. (When signing moves to
    // the vault, the same comparison is made on the bytes BEFORE they are
    // signed.) Between the check and the push nothing else can run: the
    // check, `start-tx`, the adds and `finish-tx` are one entry of this
    // supervisor's queue (`entryQueue`: no other call into the plugins is
    // made meanwhile), inside the Web Lock every transaction of this origin
    // takes (`withTransactionLock`: no other tab's or frame's), and from
    // `start-tx` to the push it is synchronous code. What could still
    // differ is what a plugin called DURING that code adds to the open
    // transaction (a sender hook, a latch, the refill): that is exactly
    // what this comparison catches (host-submit.test.ts: an action
    // appended, prepended, missing or changed is not pushed).
    //
    // THIS IS ON THE PATH OF EVERY REQUEST OF EVERY LEGACY PLUGIN, of every
    // legacy page. With no client plugin's transaction open (`hostTx`
    // undefined: always, for a legacy page's call) it is ONE comparison
    // and a return: it reads nothing of the request, allocates nothing,
    // changes nothing and cannot throw. IT MUST STAY SO: anything added
    // here goes below the first line.
    //
    // And it is a door a transaction must be SEEN to pass: `hostSubmit`
    // requires afterwards that exactly one push passed here. A legacy
    // plugin that sent nothing, or sent the transaction somewhere this
    // does not look, has not sent the checked transaction.
    checkOutgoing(req: HttpRequest): void {
        const guard = this.hostTx;
        if (!guard) return;
        let path: string;
        try {
            path = new URL(req.uri, window.location.href).pathname;
        } catch {
            path = req.uri;
        }
        if (!path.endsWith("/push_transaction")) return;
        const body = bytesOf(req.body?.val);
        if (guard.seen++ > 0) throw new Error("host: one transaction is sent for a client plugin's request, not two");
        // (The words say what differs: an account that signs with something other than one key is told so.)
        const why = guard.why(body, guard.made);
        if (why !== undefined) throw new Error(`host: ${why}`);
        // A CLIENT PLUGIN'S TRANSACTION WAITS FOR APPLICATION, NOT FINALITY:
        // the push is sent with `wait_for=applied` (the body is untouched;
        // only this one checked request's address gains the query). What
        // counts for the plugin is that the transaction is in a block;
        // finality is a later status. It is also what makes the reply name
        // the block (`pushAnswered`). The legacy `transact` plugin sends no
        // `wait_for` (the node then waits for finality); should its address
        // ever ask for another wait, the request is refused, not rewritten.
        // A legacy page's own push is not touched (no host transaction is open).
        const address = new URL(req.uri, window.location.href);
        const asked = address.searchParams.get("wait_for");
        if (asked !== null && asked !== "applied")
            throw new Error(`host: a client plugin's transaction waits for application, and the push asks to wait for \`${asked}\``);
        address.searchParams.set("wait_for", "applied");
        req.uri = address.toString();
        guard.passed++;
    }

    // THE CHECK before a client plugin's transaction is signed here: the one
    // function of host/consent.ts (`checkSubmit` -> `checkHostTransaction`),
    // on the transaction's packed bytes, with the page's app as THIS frame
    // recorded it and with this origin's stores. Called by `hostSubmit`
    // before `start-tx`. (When signing moves to the vault's origin this is
    // what moves: the vault makes the same check on the bytes it signs.)
    // Rejects with why it is not signed; resolves to exactly what may be.
    private async checkHostSubmit(app: string, user: string, transaction: HostTransaction): Promise<Checked> {
        const [{ checkSubmit, readAutoFill }, { idbVouches }, { readSession }, { browserEnv }, { readVerifiers }] = await Promise.all([
            import("./host/consent"),
            import("./host/vouches"),
            import("./host/session-reader"),
            import("./host/token-reader"),
            import("./host/verifiers"),
        ]);
        const chain = await chainIdPromise;
        /** One GraphQL query of a service, with the user's token; undefined: the node did not answer it. */
        const ask = async (service: string, query: string) => {
            const token = this.getActiveQueryToken();
            const answer = await fetch(siblingUrl(null, service, "/graphql"), {
                method: "POST",
                headers: { "Content-Type": "application/graphql", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
                body: query,
            });
            return answer.ok ? answer.text() : undefined;
        };
        return checkSubmit(transaction, app, user, chain, {
            // Which verify services the page's app may name in evidence: the chain's word, read
            // here again (host/verifiers.ts). Asked only for a transaction that carries evidence.
            verifiers: (other) => readVerifiers(other, ask),
            enteredAs: async (other) => {
                // The page's own app: the key store's own answer. Another app (the one that keeps a
                // standing permission): its sealed record, read directly; unreadable is nobody.
                if (other === app)
                    return this.supervisorCall(getCallArgs("host", "accounts", "api", "get-current-user", [])) ?? undefined;
                const read = await readSession(other, chain, browserEnv());
                return read.ok ? (read.session.user ?? undefined) : undefined;
            },
            vouched: (c, u, service, other) => idbVouches(window.indexedDB).has(c, u, service, other),
            autoFill: (u) => readAutoFill(u, ask),
        });
    }

    // For host/frame.ts only: ONE transaction of `transaction.actions`, as
    // `user`, signed by the key store behind `transact` exactly as a legacy
    // plugin's actions are. Each action is added as its own service's (the
    // broker of client plugins has already established that the plugin of
    // that service asked for it): `transact` reads the service from the call
    // stack, so the service is pushed as the caller for that one call.
    //
    // WHAT IS CHECKED HERE, whatever the caller did: the page's app is read
    // from the calling window's origin (never from a message; where the
    // browser has no `location.ancestorOrigins`, as in Firefox, that origin
    // is the `event.origin` host/frame.ts recorded for the page's window);
    // then THE CHECK (`checkHostSubmit`) before `start-tx`; and when the
    // transaction is pushed, that it has exactly the checked actions
    // (`checkOutgoing`) and exactly the checked evidence after the key
    // store's own claim and proof: nothing is added after the check. The
    // legacy refill of fuel is switched off for it (see `call`).
    // Resolves when `finish-tx` returns (the node has the transaction in a
    // block); rejects with the plugin's or the node's reason, as text with
    // a kind (psibase_client_plugin::kind).
    hostSubmit(
        callerOrigin: string,
        user: string,
        transaction: HostTransaction,
    ): Promise<{ block: number; floor: number }> {
        const { actions } = transaction;
        const run = async () => {
            // The block the node said the transaction is in (0: it did not say), and the block the session reads from afterwards.
            let applied = { block: 0, floor: 0 };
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
                const app = this.parentOrigination?.app;
                assertTruthy(app, "Not an app of this network");
                // Refused before any plugin is loaded: an empty list, and
                // what needs the user's confirmation (nothing here asks).
                if (actions.length === 0) throw new Error("host: a transaction with no action");
                if (transaction.confirm) throw new Error("declined: this needs your confirmation, which this client cannot ask for yet");
                const { whyNotSigned, signerOutOfBounds } = await import("./host/consent");
                await this.preload([pluginId("transact", "plugin")]);
                await this.plugins.instantiateAll();
                await withTransactionLock(async () => {
                    this.context = this.getCallContext();
                    const current = this.supervisorCall(
                        getCallArgs("host", "accounts", "api", "get-current-user", []),
                    );
                    if (current !== user)
                        throw new Error(`not-signed-in: this app is no longer entered as ${user}`);
                    // THE CHECK, before anything is started.
                    const checked = await this.checkHostSubmit(app, user, transaction);
                    // EVIDENCE (the plugin's `submit_with`): the legacy `transact` plugin, which signs here, takes
                    // less than the contract allows (one proof 262,144 bytes; claims and proofs together
                    // 1,048,576: its `add-evidence`). More is refused HERE in the host's words, before the
                    // transaction is started; and it is the CHECKED copies that are measured, as it is they
                    // that are added below: nothing reads `transaction.evidence` after the check.
                    const tooMuch = signerOutOfBounds(checked.evidence);
                    if (tooMuch) throw new Error(`host: evidence: ${tooMuch}`);
                    const startTx = () =>
                        this.supervisorCall(getCallArgs("transact", "admin", "admin", "start-tx", []));
                    // From here until this transaction is over: the legacy refill is off, and what is pushed is compared.
                    const guard = (this.hostTx = {
                        seen: 0,
                        passed: 0,
                        block: 0,
                        floor: 0,
                        made: [],
                        why: (signed, made) => {
                            try {
                                return whyNotSigned(signed, checked, made);
                            } catch {
                                return "the transaction about to be sent is not the one that was checked";
                            }
                        },
                    });
                    startTx();
                    // `finished`: finish-tx was reached (it may still fail). Until then, what was added is emptied below.
                    let finished = false;
                    try {
                        for (const action of actions) {
                            this.context.stack.push(action.service, "client-plugin");
                            try {
                                this.call(
                                    getCallArgs("transact", "plugin", "api", "add-action-to-transaction", [
                                        action.method,
                                        action.data,
                                    ]),
                                );
                            } finally {
                                this.context.stack.pop();
                            }
                        }
                        // The CHECKED evidence, piece by piece in its order, under the page's app's name: the
                        // legacy plugin puts each claim after the key's own and each proof after the signature
                        // (`add-evidence`). What leaves is compared with the same list (`whyNotSigned`).
                        for (const piece of checked.evidence) {
                            this.context.stack.push(app, "client-plugin");
                            try {
                                this.call(
                                    getCallArgs("transact", "plugin", "api", "add-evidence", [
                                        { verifyService: piece.verifyService, rawData: piece.claim.data },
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
                        this.supervisorCall(getCallArgs("transact", "admin", "admin", "finish-tx", []));
                        // finish-tx returned as if all went well: then exactly ONE transaction passed the
                        // door (`checkOutgoing`), the checked one. None (the plugin sent nothing, or sent it
                        // by a path the door does not see), or one that was refused there and the refusal
                        // swallowed: this is not success, whatever the plugin answered.
                        if (guard.seen !== 1 || guard.passed !== 1) throw new Error("host: the transaction was not sent through the checked door");
                        applied = { block: guard.block, floor: guard.floor };
                    } finally {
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
                        this.hostTx = undefined;
                    }
                });
            } catch (e) {
                if (e instanceof PromptSignal)
                    throw new Error("needs-user: this needs a question the supervisor cannot ask from here");
                const err = getRecoverableError(e);
                if (err) throw new Error(`chain: ${err.message}`);
                throw e;
            } finally {
                this.hostTx = undefined;
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
            return applied;
        };
        const next = this.entryQueue.then(run, run);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // For live/ only (the feed of the user's installed apps; the rules are
    // in live/home-page.ts): one turn with the plugins, made AS THE PAGE at
    // `pageOrigin`. It takes its turn like any plugin call, and like one it
    // ends with every plugin instance discarded.
    //
    // The calls are made as the app of that origin, exactly as that page's
    // own plugin calls are, so each plugin's authorization decides what the
    // page may read. Whether the page may have a turn at all is decided by
    // live/grants.ts from `caller` and `user`, which this reports. `app`,
    // if given, is the installed app whose plugin is loaded: `view` calls
    // its `host:home/view` and no other function, and `token` is the
    // signed-in user's query token for that same app.
    asPage<T>(
        pageOrigin: string,
        app: string | undefined,
        run: (turn: PageTurn) => T,
    ): Promise<T> {
        const turn = async () => {
            try {
                const began = performance.now();
                await networkNamePromise;
                this.setParentOrigination(pageOrigin);
                const caller = this.parentOrigination?.app;
                assertTruthy(caller, "Not an app of this network");
                await this.preload([
                    pluginId("host", "auth"),
                    pluginId(PERMISSIONS_SERVICE, "plugin"),
                    ...(app ? [pluginId(app, VIEW_PLUGIN)] : []),
                ]);
                await this.plugins.instantiateAll();
                const loadMs = performance.now() - began;

                return await withTransactionLock(async () => {
                    this.context = this.getCallContext();
                    // An empty transaction context, as every plugin call has.
                    const emptyTx = () =>
                        this.supervisorCall(
                            getCallArgs("transact", "admin", "admin", "start-tx", []),
                        );
                    emptyTx();
                    // Set when the user is to be asked: the stored
                    // question must be left as it is.
                    let asking = false;
                    try {
                        // Who is signed in, and the storage entries that
                        // was read from: live/ watches those between turns.
                        const [current, userKeys] = withStorageMark(() =>
                            this.supervisorCall(
                                getCallArgs("host", "accounts", "api", "get-current-user", []),
                            ),
                        );
                        const user: string | undefined = current ?? undefined;
                        // The user's token kept for an app they signed in
                        // to on this device. A token is the user's at any
                        // host (gofractally/psibase#2328), so which app it
                        // was kept for only says where they signed in.
                        const tokenKeptFor = (of: string): string | undefined =>
                            (user &&
                                this.supervisorCall(
                                    getCallArgs("host", "auth", "api", "get-active-query-token", [of, user]),
                                )) ||
                            undefined;
                        // The token `app`, the app named to this turn, is
                        // queried with: the user's, if they signed in to
                        // that app here. An app that may know every user
                        // is asked with the token of the page that asks,
                        // where the user is signed in.
                        const token: string | undefined = app
                            ? (tokenKeptFor(app) ??
                              (KNOWS_EVERY_USER.has(app) ? tokenKeptFor(caller) : undefined))
                            : undefined;
                        const view = (method: string, params: unknown[]) => {
                            assertTruthy(app, "This turn names no app");
                            try {
                                return this.call(
                                    getCallArgs(app, VIEW_PLUGIN, VIEW_INTERFACE, method, params),
                                );
                            } catch (e) {
                                // The plugin would ask the user (there is
                                // nobody to ask: this is not the user's
                                // call), or said no. Never bypassed.
                                const refused =
                                    typeof e === "object" &&
                                    e !== null &&
                                    getRecoverableError(e)?.code === UNAUTHORIZED_CODE;
                                if (e instanceof PromptSignal || refused)
                                    throw new NotAllowed();
                                throw e;
                            }
                        };
                        // The permission prompt plugins use, asked by the
                        // supervisor (so it is the one asked about) on
                        // behalf of nobody: whether `user` trusts `caller`
                        // with what `words` say. `caller` is the page's
                        // app as worked out above, never an argument.
                        const askUser = (words: string): boolean => {
                            try {
                                return (
                                    this.supervisorCall(
                                        getCallArgs(PERMISSIONS_SERVICE, "plugin", "api", "is-authorized", [
                                            caller,
                                            "high",
                                            ["", "", words],
                                            "live-apps",
                                            [],
                                        ]),
                                    ) === true
                                );
                            } catch (e) {
                                if (!(e instanceof PromptSignal && e.kind === "prompt")) throw e;
                                asking = true;
                                throw new NeedsUser();
                            }
                        };
                        // What the node admits the events socket with:
                        // the guest's token, or else the user's, from the
                        // page that asks.
                        const admission = (): string | undefined =>
                            loadGuestSession()?.token ?? tokenKeptFor(caller);
                        const result = run({ caller, user, userKeys, token, admission, loadMs, view, askUser });
                        // The instances are disposed below: nothing may
                        // be left to run after this returns.
                        assert(
                            typeof (result as any)?.then !== "function",
                            "A turn with the plugins must be synchronous",
                        );
                        return result;
                    } finally {
                        // A view only reads. There is no finish-tx here:
                        // whatever a plugin added to the transaction is
                        // thrown away, never signed and never sent.
                        if (!asking) emptyTx();
                    }
                });
            } finally {
                this.plugins.disposeAll();
                this.cleanupSessionState();
            }
        };
        const next = this.entryQueue.then(turn, turn);
        this.entryQueue = next.catch(() => undefined);
        return next;
    }

    // This is an entrypoint for apps to call into plugins.
    async entry(
        callerOrigin: string,
        id: string,
        args: QualifiedFunctionCallArgs,
    ): Promise<any> {
        const run = async () => {
            // A call that has not finished after a while is very likely
            // waiting on something that will never arrive. It can only hold
            // up this tab, and this says what it is.
            const slow = window.setTimeout(
                () =>
                    console.error(
                        `Supervisor: the call ${args.service}:${args.plugin}/${args.intf ?? ""}.${args.method} from ${callerOrigin} has not finished after 30 s; later calls from this tab wait for it.`,
                    ),
                30_000,
            );
            try {
                await this.lockedEntry(callerOrigin, id, args);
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
    ): Promise<any> {
        try {
            await networkNamePromise;
            args = await toHomepageAlias(args);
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

            // The origin-wide lock covers the transaction context and
            // nothing else. Everything inside is synchronous, so the lock
            // cannot be held across a wait: a tab whose plugins never finish
            // loading (above) never takes it, and cannot stop another tab.
            const result = await withTransactionLock(async () => {
                this.context = this.getCallContext();

                // Starts the tx context.
                this.supervisorCall(
                    getCallArgs("transact", "admin", "admin", "start-tx", []),
                );

                // Make a *synchronous* call into the plugin. It can be fully synchronous since everything was
                //   preloaded.
                const result = this.call(args);

                // Closes the current tx context. If actions were added, tx is submitted.
                const txResult = this.supervisorCall(
                    getCallArgs("transact", "admin", "admin", "finish-tx", []),
                );
                if (txResult !== null && txResult !== undefined) {
                    console.warn(txResult);
                }
                return result;
            });

            // Send plugin result to parent window
            this.replyToParent(id, result);
        } catch (e) {
            let result: any;
            if (e instanceof PromptSignal && e.kind === "prompt") {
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
                    ? new PluginErrorObject(err.producer, err.message)
                    : e;
            }
            this.replyToParent(id, result);
        } finally {
            this.plugins.disposeAll();
            this.cleanupSessionState();
        }
    }
}
