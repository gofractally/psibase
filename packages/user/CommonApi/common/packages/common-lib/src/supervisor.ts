import { siblingUrl } from "./rpc";
import {
    buildFunctionCallRequest,
    toString,
} from "./messaging/function-call-request";
import {
    PluginId,
    pluginString,
    QualifiedPluginId,
} from "./messaging/plugin-id";
import { buildPreLoadPluginsRequest } from "./messaging/preload-plugins-request";
import { type WarmReport, buildWarmRequest } from "./messaging/warm-request";
import { isSupervisorProgress } from "./messaging/progress";
import { type Progress, Waits, drawProgress } from "./progress-strip";
import {
    isSupervisorInitialized,
    isSupervisorStartupFailed,
    isFunctionCallResponse,
    FunctionCallResponse,
    FunctionCallArgs,
    buildGetJsonRequest,
    isPluginErrorObject,
    isGenericErrorObject,
    PluginError,
    GenericError,
    isRedirectErrorObject,
    type OwnEvents,
    buildOwnEventsRequest,
    isOwnEventsMessage,
    type LiveFeed,
    type LiveAppsPayload,
    type LiveAppsRequest,
    LIVE_APPS_NOT_GRANTED,
    buildLiveAppsRequest,
    isLiveAppsMessage,
    SUPERVISOR_PING,
} from "./messaging";
import { assertTruthy } from "./utils";
import { handlePluginUserPrompt } from "./prompts";

const SupervisorIFrameId = "iframe-supervisor" as const;

type SupervisorLoadState =
    | { status: "pending" }
    | { status: "ready" }
    | { status: "failed"; error: GenericError };

interface LoadWaiter {
    resolve: (value?: unknown) => void;
    reject: (reason?: unknown) => void;
}

interface Options {
    supervisorSrc?: string;
    /**
     * `false`: the strip that says what the page is waiting for is not
     * drawn (progress-strip.ts). For a page that shows its own from the
     * same reports: `onProgress`.
     */
    progress?: boolean;
}

export type AutoRedirectConfig = {
    enabled: boolean;
    returnPath: string;
};

const setupSupervisorIFrame = (src: string) => {
    const iframe = document.createElement("iframe");
    iframe.id = SupervisorIFrameId;
    iframe.src = src;
    iframe.style.display = "none";

    if (
        document.readyState === "complete" ||
        document.readyState === "interactive"
    ) {
        document.body.appendChild(iframe);
    } else {
        document.addEventListener("DOMContentLoaded", () => {
            document.body.appendChild(iframe);
        });
    }
};

const sameOrigin = (a: string, b: string) => {
    try {
        return new URL(a).origin === new URL(b).origin;
    } catch {
        return false;
    }
};

/**
 * What a call fails with on a page of the node's own (a host named `x-…`)
 * whose visitor has no chain account signed in: see `noChainAccount`.
 */
export const NOT_SIGNED_IN_TO_NETWORK =
    "Not signed in to the network: this needs a chain account.";

const my = new URL(window.location.href);
const myOrigin = `${my.protocol}//${my.hostname}${my.port ? ":" + my.port : ""}`;

// Convenient library for users to interact with the supervisor.
export class Supervisor {
    private static instance: Supervisor;
    private loadState: SupervisorLoadState = { status: "pending" };
    private iframeCreated = false;
    private supervisorSrc: string;

    private constructor(options?: Options) {
        this.supervisorSrc =
            options?.supervisorSrc || siblingUrl(undefined, "supervisor");
        this.listenToRawMessages();
        if (options?.progress !== false) drawProgress((listener) => this.onProgress(listener));
    }

    // -----------------------------------------------------------------
    // What the page is waiting for.

    private progressListeners = new Set<(p: Progress) => void>();
    private tellProgress = (p: Progress) => {
        for (const listener of [...this.progressListeners]) {
            try {
                listener(p);
            } catch (e) {
                console.error(e);
            }
        }
    };
    private waits = new Waits(this.tellProgress);

    /**
     * Tells `listener` what this page is waiting for: `waiting` when the
     * page starts waiting for the supervisor, the supervisor's own reports
     * while it does (which step it is at, the service concerned, how many
     * pieces are done so far), and `idle` when everything the page asked
     * for has come back. Returns the function that stops it.
     *
     * The strip common-lib draws by default is made from these and nothing
     * else; a page that wants its own turns that one off
     * (`getSupervisor({ progress: false })`) and listens here.
     */
    public onProgress(listener: (p: Progress) => void): () => void {
        this.progressListeners.add(listener);
        return () => void this.progressListeners.delete(listener);
    }

    public static getInstance(options?: Options) {
        if (!Supervisor.instance) {
            Supervisor.instance = new Supervisor(options);
            return Supervisor.instance;
        }

        if (
            options?.supervisorSrc &&
            Supervisor.instance.supervisorSrc !== options.supervisorSrc
        ) {
            console.warn(
                "Supervisor has already been instantiated with different options. New options have been ignored.",
            );
        }

        return Supervisor.instance;
    }

    /**
     * Whether this page uses the legacy supervisor (something asked for it).
     * `clientPlugin()` reads this to choose its frame: a page that uses both
     * shares the legacy frame; a page that uses only the host gets the
     * host-only one. (So outside the dock. In the dock, where the dock
     * carries, the client plugin of either kind of page is carried by the
     * dock, and this decides nothing there: client-plugin.ts.)
     */
    public static get inUse(): boolean {
        return !!Supervisor.instance;
    }

    private ensureIFrame() {
        if (this.iframeCreated) {
            return;
        }
        this.iframeCreated = true;
        // A page may have started the frame itself, in its HTML, so that it
        // loads beside the page's scripts. It is taken over as it is. It
        // may have said it was ready before anything here listened, so it
        // is asked: now if the supervisor's document is in it, and when it
        // loads.
        const existing = document.getElementById(SupervisorIFrameId);
        if (existing instanceof HTMLIFrameElement && sameOrigin(existing.src, this.supervisorSrc)) {
            const ask = () => existing.contentWindow?.postMessage({ type: SUPERVISOR_PING }, this.supervisorSrc);
            // A frame that has not loaded yet still holds its first, empty
            // document, which is this page's own: a message posted to it
            // for the supervisor's origin does not throw, the browser drops
            // it and logs that as a fault of the page. Such a frame can be
            // read from here; the supervisor's cannot.
            const notLoadedYet = () => {
                try {
                    return existing.contentWindow?.location.href !== undefined;
                } catch {
                    return false;
                }
            };
            existing.addEventListener("load", ask);
            if (!notLoadedYet()) ask();
            return;
        }
        // One that is something else's is not used.
        existing?.remove();
        setupSupervisorIFrame(this.supervisorSrc);
    }

    private pendingRequests: {
        id: string;
        details: string;
        autoRedirectConfig: AutoRedirectConfig;
        resolve: (result: unknown) => void;
        reject: (result: unknown) => void;
    }[] = [];

    private removePendingRequestById(id: string) {
        const request = this.pendingRequests.find((req) => req.id === id);
        this.pendingRequests = this.pendingRequests.filter(
            (req) => req.id !== id,
        );
        return request;
    }

    private onLoadPromiseResolvers: LoadWaiter[] = [];

    private listenToRawMessages() {
        window.addEventListener("message", (event) =>
            this.handleRawEvent(event),
        );
    }

    private handleRawEvent(messageEvent: MessageEvent) {
        if (
            messageEvent.origin !== myOrigin &&
            messageEvent.origin !== this.supervisorSrc
        ) {
            return;
        }

        if (messageEvent.origin !== this.supervisorSrc) {
            return;
        }

        // The supervisor frame has no session to act with (the node requires
        // one before serving app queries). Only this page can navigate, so
        // it sends the visitor to sign in and come back here.
        if (
            messageEvent.data &&
            messageEvent.data.type === "PSIBASE_SIGN_IN_REQUIRED"
        ) {
            this.onSignInRequired(messageEvent.data.enter);
            return;
        }

        if (isSupervisorProgress(messageEvent.data)) {
            this.tellProgress(messageEvent.data.payload);
            return;
        }

        try {
            if (isSupervisorInitialized(messageEvent.data)) {
                this.onSupervisorInitialized();
            } else if (isSupervisorStartupFailed(messageEvent.data)) {
                this.onSupervisorStartupFailed(
                    messageEvent.data.payload.message,
                );
            } else if (isFunctionCallResponse(messageEvent.data)) {
                this.onFunctionCallResponse(messageEvent.data);
            }
        } catch (e) {
            if (e instanceof Error) {
                console.error(e.message);
                return;
            }
            console.error(`Unrecognized error: ${JSON.stringify(e, null, 2)}`);
        }
    }

    public get isSupervisorInitialized(): boolean {
        return this.loadState.status === "ready";
    }

    private onSupervisorInitialized() {
        this.loadState = { status: "ready" };
        this.settleLoadWaiters((waiter) => waiter.resolve());
    }

    private signInRequested = false;

    /**
     * `enter`: a request of the key vault's frame under this page, when the
     * supervisor passes one on (a key is wanted here and the vault has to
     * place it: gofractally/psibase#2334). It is the vault's: carried to the
     * sign-in page as it came, never read here.
     */
    private onSignInRequired(enter?: unknown) {
        if (this.signInRequested || window.top !== window) return;
        // A page of one of the node's own services (a host named `x-…`, such
        // as the node's admin page) is not an app that a chain account enters:
        // its visitor may be the node's admin with no chain account at all.
        // It is never sent away to sign in to the chain. What it asked of the
        // supervisor fails instead, for the page to show beside what it does
        // not need an account for.
        if (window.location.hostname.startsWith("x-")) {
            this.failForNoChainAccount();
            return;
        }
        this.signInRequested = true;
        const next = new URLSearchParams({
            app: window.location.hostname.split(".")[0],
            path: window.location.pathname + window.location.search,
            refresh: "1",
            ...(typeof enter === "string" && /^[A-Za-z0-9._~-]{1,512}$/.test(enter) ? { enter } : {}),
        });
        window.location.assign(`${this.supervisorSrc}/sign-in.html?${next}`);
    }

    /**
     * Set on a page of the node's own once the supervisor's frame has said
     * that a sign-in is required. The frame says so in the place of an
     * answer: the call that met it is never replied to, and having said it
     * once the frame does not say it again. So from then on, and until the
     * page is loaded anew, nothing this page asks of the supervisor is
     * waited for: what is waiting fails with this, and so does what is asked
     * later.
     */
    private noChainAccount?: GenericError;

    /** What is waiting on the supervisor by a listener of its own (not in `pendingRequests`): how each is ended. */
    private stranded = new Set<(error: GenericError) => void>();

    private failForNoChainAccount() {
        if (this.noChainAccount) return;
        const error = new GenericError(NOT_SIGNED_IN_TO_NETWORK);
        this.noChainAccount = error;
        const waiting = this.pendingRequests;
        this.pendingRequests = [];
        for (const request of waiting) request.reject(error);
        for (const end of [...this.stranded]) end(error);
    }

    private onSupervisorStartupFailed(message: string) {
        const error = new GenericError(message);
        this.loadState = { status: "failed", error };
        this.settleLoadWaiters((waiter) => waiter.reject(error));
    }

    private settleLoadWaiters(settle: (waiter: LoadWaiter) => void) {
        const waiters = this.onLoadPromiseResolvers;
        this.onLoadPromiseResolvers = [];
        waiters.forEach(settle);
    }

    private onFunctionCallResponse(response: FunctionCallResponse) {
        const pendingRequest = this.pendingRequests.find(
            (req) => req.id === response.id,
        );
        if (!pendingRequest) {
            // (An answer to a call that was failed for want of a chain account: the page has had its answer.)
            if (this.noChainAccount) return;
            throw Error(`Received unexpected response from supervisor.`);
        }

        const { result } = response;

        const resolved = this.removePendingRequestById(response.id);
        assertTruthy(resolved, "Resolved pending request");

        if (isRedirectErrorObject(result)) {
            if (pendingRequest.autoRedirectConfig.enabled) {
                handlePluginUserPrompt(
                    result,
                    pendingRequest.autoRedirectConfig.returnPath,
                );
            } else {
                pendingRequest.reject(result);
            }
            return;
        }
        if (isPluginErrorObject(result)) {
            const { service, plugin } = result.pluginId;

            // A SEND THAT BECAME A PROPOSAL (a shared account is in use) is answered as not done, with the kind
            // "proposed: " first, so that the page says so. It is what was expected, not a failure: one line, as
            // information. Anything else is an error, as ever.
            if (result.message.startsWith("proposed: ")) {
                console.info(`${resolved.details}: ${result.message}`);
            } else {
                console.error(`Call to ${resolved.details} failed`);
                console.error(`[${service}:${plugin}] ${result.message}`);
            }
            const resultAsError = new PluginError(
                result.pluginId,
                result.message,
                result.refusal,
            );
            pendingRequest.reject(resultAsError);
            return;
        }

        if (isGenericErrorObject(result)) {
            console.error(`Call to ${resolved.details} failed`);
            console.error(result.message);
            const resultAsError = new GenericError(result.message);
            pendingRequest.reject(resultAsError);
            return;
        }

        pendingRequest.resolve(response.result);
    }

    private getSupervisorIframe(): HTMLIFrameElement {
        if (!this.isSupervisorInitialized)
            throw new Error(`Supervisor is not initialized`);
        const iframe = document.getElementById(
            SupervisorIFrameId,
        ) as HTMLIFrameElement;
        if (!iframe) throw new Error(`Failed to find supervisor iframe`);
        if (!iframe.contentWindow)
            throw new Error(`Failed to access iframe contentWindow`);
        return iframe;
    }

    // `waitedFor`: the page is waiting for the answer (not so for what is
    // only fetched ahead).
    private async sendRequest(
        description: string,
        autoRedirectConfig: AutoRedirectConfig,
        request: any,
        waitedFor = true,
    ): Promise<any> {
        const over = waitedFor ? this.waits.begin() : () => {};
        try {
            return await this.sendRequestNow(description, autoRedirectConfig, request);
        } finally {
            over();
        }
    }

    private async sendRequestNow(
        description: string,
        autoRedirectConfig: AutoRedirectConfig,
        request: any,
    ): Promise<any> {
        if (this.noChainAccount) throw this.noChainAccount;
        await this.onLoaded();
        if (this.noChainAccount) throw this.noChainAccount;
        const iframe = this.getSupervisorIframe();

        return new Promise((resolve, reject) => {
            this.pendingRequests.push({
                id: request.id,
                details: description,
                autoRedirectConfig,
                resolve,
                reject,
            });
            if (iframe.contentWindow) {
                iframe.contentWindow.postMessage(request, this.supervisorSrc);
            } else {
                reject("Failed to get supervisor iframe");
            }
        });
    }

    private async onLoaded() {
        this.ensureIFrame();
        if (this.loadState.status === "failed") throw this.loadState.error;
        if (this.loadState.status === "ready") return;
        return new Promise((resolve, reject) => {
            this.onLoadPromiseResolvers.push({ resolve, reject });
        });
    }

    public functionCall(
        args: FunctionCallArgs,
        autoRedirectConfig: AutoRedirectConfig = {
            enabled: true,
            returnPath: "/",
        },
    ) {
        const request = buildFunctionCallRequest(args);
        return this.sendRequest(toString(args), autoRedirectConfig, request);
    }

    public getJson(plugin: QualifiedPluginId) {
        const request = buildGetJsonRequest(plugin);
        const autoRedirectConfig: AutoRedirectConfig = {
            enabled: true,
            returnPath: "/",
        };
        return this.sendRequest(
            `Get JSON: ${pluginString(plugin)}`,
            autoRedirectConfig,
            request,
        );
    }

    public preLoadPlugins(plugins: PluginId[]) {
        // Fully qualify any plugins with default values
        const fqPlugins: QualifiedPluginId[] = plugins.map((plugin) => ({
            ...plugin,
            plugin: plugin.plugin || "plugin",
        }));

        const request = buildPreLoadPluginsRequest(fqPlugins);
        const autoRedirectConfig: AutoRedirectConfig = {
            enabled: false,
            returnPath: "/",
        };
        return this.sendRequest(
            `Preload plugins: ${fqPlugins.map((p) => `${p.service}:${p.plugin}`).join(", ")}`,
            autoRedirectConfig,
            request,
        );
    }

    /**
     * Asks the supervisor to fetch ahead what `apps` (host names:
     * "tokens") are made of, for someone likely to open them next: their
     * permanent files into the browser's cache, their plugins prepared.
     *
     * The supervisor does it only for someone signed in to an account, only
     * when the network's home page asks, when the browser is idle and the
     * connection is neither metered nor slow, and once per app and version.
     * Otherwise it does nothing and says why.
     * Never rejects: the answer is what was done for each app.
     */
    public warm(apps: string[]): Promise<WarmReport[]> {
        return this.sendRequest(
            `Warm: ${apps.join(", ")}`,
            { enabled: false, returnPath: "/" },
            buildWarmRequest(apps),
            false,
        ).then(
            (report) => (Array.isArray(report) ? (report as WarmReport[]) : []),
            () => [],
        );
    }

    /**
     * STOPGAP for gofractally/psibase#2311 phase 4 (see
     * messaging/own-events.ts): runs `query` (GraphQL text) against this
     * page's own service as the signed-in user, and keeps the page
     * subscribed to that service's events from the block after the answer.
     * The supervisor holds the socket and the credential; this page names
     * neither a service nor a token.
     *
     * `onMessage` is called in order: `result` first, then `events`. After
     * `reset` or `gap` what the page holds is no longer current, and after
     * `closed` nothing more comes: stop (the function returned) and call
     * this again to go on. The supervisor learns of a sign-out or a change
     * of account only at this page's next plugin call, so also stop and ask
     * again whenever the page's own current user changes.
     */
    public queryOwnService(
        query: string,
        onMessage: (message: OwnEvents) => void,
    ) {
        const id = window.crypto.randomUUID?.() ?? Math.random().toString();
        let done = false;
        // The page waits for the first answer.
        const answered = this.waits.begin();
        const strand = () => {
            if (done) return;
            finish();
            onMessage({ kind: "closed" });
        };
        const finish = () => {
            done = true;
            answered();
            window.removeEventListener("message", listener);
            this.stranded.delete(strand);
        };
        const listener = (event: MessageEvent) => {
            if (
                event.origin !== this.supervisorSrc ||
                !isOwnEventsMessage(event.data) ||
                event.data.id !== id
            )
                return;
            answered();
            if (event.data.payload.kind === "closed") finish();
            onMessage(event.data.payload);
        };
        const post = async (text?: string) => {
            if (this.noChainAccount) throw this.noChainAccount;
            await this.onLoaded();
            this.getSupervisorIframe().contentWindow!.postMessage(
                buildOwnEventsRequest(id, text),
                this.supervisorSrc,
            );
        };
        window.addEventListener("message", listener);
        this.stranded.add(strand);
        post(query).catch(() => {
            if (done) return;
            finish();
            onMessage({ kind: "closed" });
        });
        return () => {
            if (done) return;
            finish();
            post().catch(() => {});
        };
    }

    // -----------------------------------------------------------------
    // The apps the user installed, kept live by the supervisor
    // (messaging/live-apps.ts). For the network's home page, and for apps
    // the user granted it to: any other is refused with
    // LIVE_APPS_NOT_GRANTED and may ask with `requestLiveAppsAccess`. The
    // supervisor knows the app from this page's origin; nothing here names
    // the page or carries a credential.

    /** Sends one live-apps request; `onPayload` gets each answer to it. */
    private liveApps(
        action: LiveAppsRequest["action"],
        app: string | undefined,
        onPayload: (payload: LiveAppsPayload) => void,
    ) {
        const id = window.crypto.randomUUID?.() ?? Math.random().toString();
        // The page waits for the first answer.
        const answered = this.waits.begin();
        const given = onPayload;
        onPayload = (payload) => {
            answered();
            given(payload);
        };
        const listener = (event: MessageEvent) => {
            if (
                event.origin === this.supervisorSrc &&
                isLiveAppsMessage(event.data) &&
                event.data.id === id
            )
                onPayload(event.data.payload);
        };
        const strand = (error: GenericError) =>
            onPayload({ kind: "error", message: error.message });
        const post = async (what: LiveAppsRequest["action"]) => {
            if (this.noChainAccount) throw this.noChainAccount;
            await this.onLoaded();
            this.getSupervisorIframe().contentWindow!.postMessage(
                buildLiveAppsRequest(id, what, app),
                this.supervisorSrc,
            );
        };
        window.addEventListener("message", listener);
        this.stranded.add(strand);
        post(action).catch((e) =>
            onPayload({ kind: "error", message: String(e?.message ?? e) }),
        );
        return {
            post,
            forget: () => {
                answered();
                window.removeEventListener("message", listener);
                this.stranded.delete(strand);
            },
        };
    }

    /** The message of a refusal; none if the payload is not one. */
    private static liveAppsRefusal(payload: LiveAppsPayload) {
        if (payload.kind === "not-granted") return LIVE_APPS_NOT_GRANTED;
        return payload.kind === "error" ? payload.message : undefined;
    }

    /** A request that is answered once, with a list of apps. */
    private liveAppsOnce(
        action: "list" | "install" | "remove" | "retry" | "granted" | "revoke",
        app?: string,
    ): Promise<string[]> {
        return new Promise((resolve, reject) => {
            const request = this.liveApps(action, app, (payload) => {
                request.forget();
                const refusal = Supervisor.liveAppsRefusal(payload);
                if (refusal !== undefined) reject(new GenericError(refusal));
                else if (payload.kind === "apps" || payload.kind === "granted")
                    resolve(payload.apps);
            });
        });
    }

    /**
     * Keeps the user's installed apps live and calls `onFeed` with what to
     * show: at once, then at most once per block, and when something
     * changes that has no block. Each call carries every app's state and
     * card and the notices that are new since the call before. `onError`
     * is called if the supervisor refuses (LIVE_APPS_NOT_GRANTED if this
     * app has not been granted) or the feed ends; nothing comes after it.
     * Returns the function that stops the feed.
     */
    public subscribeLiveApps(
        onFeed: (feed: LiveFeed) => void,
        onError: (message: string) => void = () => {},
    ) {
        let done = false;
        const request = this.liveApps("subscribe", undefined, (payload) => {
            if (done) return;
            if (payload.kind === "feed") return onFeed(payload.feed);
            const refusal = Supervisor.liveAppsRefusal(payload);
            if (refusal === undefined) return;
            done = true;
            request.forget();
            onError(refusal);
        });
        return () => {
            if (done) return;
            done = true;
            request.forget();
            request.post("stop").catch(() => {});
        };
    }

    /** The apps the signed-in user has installed. */
    public listApps() {
        return this.liveAppsOnce("list");
    }

    /** Adds an app to them; resolves with the list after it. */
    public installApp(app: string) {
        return this.liveAppsOnce("install", app);
    }

    /** Removes an app from them; resolves with the list after it. */
    public removeApp(app: string) {
        return this.liveAppsOnce("remove", app);
    }

    /**
     * Starts one installed app again: its plugin is asked for its query
     * and the query is sent anew, for that app alone. For an app that
     * failed or is stuck; the feed shows what comes of it.
     */
    public retryApp(app: string) {
        return this.liveAppsOnce("retry", app);
    }

    /**
     * Asks that this page's app be granted the user's installed apps.
     * Resolves once it has been. If the user has to decide, the browser is
     * sent to the supervisor's prompt page and comes back to `returnPath`:
     * call this again then. Rejects if the user refused, the access was
     * revoked, or nobody is signed in.
     */
    public requestLiveAppsAccess(
        returnPath: string = window.location.pathname + window.location.search,
    ): Promise<void> {
        return new Promise((resolve, reject) => {
            const request = this.liveApps("access", undefined, (payload) => {
                request.forget();
                if (payload.kind === "access") return resolve();
                if (payload.kind === "prompt") {
                    // The same way a plugin's prompt is reached.
                    const url = new URL(`${this.supervisorSrc}/prompt.html`);
                    url.searchParams.set("returnPath", returnPath);
                    window.location.href = url.toString();
                    return;
                }
                reject(
                    new GenericError(
                        Supervisor.liveAppsRefusal(payload) ?? "No answer",
                    ),
                );
            });
        });
    }

    /** For the home page only: the apps that have been granted. */
    public listLiveAppsAccess() {
        return this.liveAppsOnce("granted");
    }

    /**
     * For the home page only: takes an app's access away. Resolves with
     * the apps that still have it.
     */
    public revokeLiveAppsAccess(app: string) {
        return this.liveAppsOnce("revoke", app);
    }
}

export const getSupervisor = Supervisor.getInstance;
/** See `Supervisor.inUse`. */
export const supervisorInUse = () => Supervisor.inUse;
