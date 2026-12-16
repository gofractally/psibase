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
import { CallContext } from "./call-context";
import { getClientKeyBytes } from "./client-key";
import { HostDb } from "./hostdb";
import { getRecoverableError } from "./plugin/errors";
import { PluginLoader } from "./plugin/plugin-loader";
import { Plugins } from "./plugin/plugins";
import {
    OriginationData,
    assert,
    isEmbedded,
    networkName,
    networkNamePromise,
    parser,
    serviceFromOrigin,
    setQueryToken,
} from "./utils";

const rootDomain = siblingUrl();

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

    readonly hostDb = new HostDb();

    parser: Promise<any>;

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
            if (plugins.length === 0) {
                return;
            }

            // Phase 0: Loads systemPlugins, including those needed to get current user (host:accounts)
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
                if (promptDetails) {
                    this.embedder = promptDetails.activeApp;
                    delete this.context; // A new one will be created with the embedder
                }
            }

            const session = this.getSession();
            setQueryToken(session.token);

            // Phase 1: Compile app plugins (NO instantiation yet — Memory deferred).
            // The sync call to getAuthServices below only touches Phase 0 plugins.
            this.loader.trackPlugins([...plugins]);
            await this.loader.processPlugins();
            await this.loader.awaitReady();

            // Phase 2: Load the auth services for all connected accounts.
            // This sync call uses accounts:plugin (Phase 0, already instantiated).
            // Skipped when the session has expired: host:http refuses the lookup,
            //  and nothing can be signed until the user reconnects.
            const sessionExpired = !!session.user && !session.token;
            const auth_services: string[] = sessionExpired
                ? []
                : this.supervisorCall(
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

    // Flush queued host:db writes to the node before replying to the app.
    private async flushAndReply(
        id: string,
        result: any,
        txSubmitted: boolean,
    ) {
        try {
            await this.hostDb.flushAndClear();
        } catch (e) {
            const detail = e instanceof Error ? e.message : String(e);
            result = new PluginErrorObject(
                { service: "host", plugin: "db" },
                `Failed to store client data (${detail}). ${
                    txSubmitted
                        ? "This call's transaction, if any, was already submitted."
                        : "This call submitted no transaction."
                }`,
            );
        }
        this.replyToParent(id, result);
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

    private getSession(): { user?: string; token?: string } {
        assertTruthy(this.parentOrigination, "Parent origination corrupted");
        assertTruthy(this.parentOrigination.app, "Root app unrecognized");

        const user = this.supervisorCall(
            getCallArgs("host", "accounts", "api", "get-current-user", []),
        );

        if (!user) {
            return {};
        }

        const token = this.supervisorCall(
            getCallArgs("host", "auth", "api", "get-active-query-token", [
                this.parentOrigination.app,
                user,
            ]),
        );
        return { user, token };
    }

    // Cleanly tear down the supervisor, free any resources, etc.
    private shutdown(): string[] {
        return this.plugins.disposeAll();
    }

    constructor() {
        this.plugins = new Plugins(this);
        this.parser = parser();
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
        return this.supervisorCall(
            getCallArgs("webcrypto", "plugin", "api", "sign", [msg, publicKey]),
        );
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
        let result: unknown;
        try {
            await networkNamePromise;
            plugin = await toHomepageAlias(plugin);
            this.setParentOrigination(callerOrigin);
            await this.preload([plugin]);
            result = this.plugins.getPlugin(plugin).plugin.getJson();
        } catch (e) {
            result = e;
        }
        try {
            await this.flushAndReply(id, result, false);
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
            await this.flushAndReply(id, result, false);
            this.cleanupSessionState();
        }
    }

    // This is an entrypoint for apps to call into plugins.
    async entry(
        callerOrigin: string,
        id: string,
        args: QualifiedFunctionCallArgs,
    ): Promise<any> {
        let result: any;
        let txSubmitted = false;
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

            this.context = this.getCallContext();

            // Starts the tx context.
            this.supervisorCall(
                getCallArgs("transact", "admin", "admin", "start-tx", []),
            );

            // Make a *synchronous* call into the plugin. It can be fully synchronous since everything was
            //   preloaded.
            const callResult = this.call(args);

            // Closes the current tx context. If actions were added, tx is submitted.
            const txResult = this.supervisorCall(
                getCallArgs("transact", "admin", "admin", "finish-tx", []),
            );
            txSubmitted = true;
            if (txResult !== null && txResult !== undefined) {
                console.warn(txResult);
            }

            result = callResult;
        } catch (e) {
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
        }
        try {
            await this.flushAndReply(id, result, txSubmitted);
        } finally {
            this.plugins.disposeAll();
            this.cleanupSessionState();
        }
    }
}
