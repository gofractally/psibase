// THE KEY STORE AND THE NODE'S COOKIE DOOR, PLAYED, for tests of what the legacy frame does when a plugin sets an
// app's session (host/session-line.ts; gofractally/psibase#3742).
//
// THE FRAME IS THE REAL ONE: `Supervisor`, its `call` that carries one plugin's call to another, and the plugins'
// host with its `sendRequest`. What is played is what stands on either side of it:
//   - THE PLUGINS OF `host`, each with the frame's own host interface in hand as a loaded plugin has it: a call one
//     makes of another goes through `syncCall`, a request through the bridge's `send-request`. They do in small
//     what the plugins' own files say, in their order:
//       host:login-prompt  api `connect-account(name)`: logs the account in to the app on top of the call
//                          (`login-to-app`), as `host`'s own page that connects an account has it done.
//       host:login         admin `login-to-app(user, app)`, `login-for(app, user)`, `adopt-vault-account-for(app,
//                          user)`: the token host:auth keeps is set; where there is none, or the node says it is no
//                          session, the log-in is signed anew, once, and that token is set; the app's current user
//                          is recorded only after the cookie was set (kept_token.rs).
//       host:auth          api `set-session(user, app, token)`: asks host:client for the app's address, posts the
//                          token to the cookie door there and reads the status: 2xx kept and `true`, 403 dropped and
//                          `false`, anything else an error (cookie.rs). IT DOES NOT CHECK WHO CALLS IT, as the real
//                          one does: what the frame itself makes of a caller is what these tests look at.
//       host:client        api `get-app-url(app)`.
//       host:accounts      api `get-current-user()`: who the app at the bottom of the call is entered as.
//     and `transact:admin`, whose two calls open and close every call of a page.
//   - THE BROWSER'S REQUEST, which the cookie door of each app's host answers with a status the test chooses.
// Nothing here is a token: what is posted is a text made up for the test.
import type { QualifiedPluginId } from "@psibase/common-lib";
import { vi } from "vitest";

import type { BridgeImports } from "@/host-interface";
import { PluginInvalid } from "@/plugin/errors";
import { Supervisor } from "@/supervisor";

import { createTransactPlugin } from "./test-plugin";

/** The network these tests are on: this frame's own origin, and an app's. */
export const NETWORK = "psibase.example";
export const SUPERVISOR_ORIGIN = `https://supervisor.${NETWORK}`;
export const originOf = (app: string) => `https://${app}.${NETWORK}`;
/** The sign-in pages' record, as it is kept (sign-in/device.ts). */
export const RECORD = "psibase.accounts.v1";

type Args = { service: string; plugin: string; intf?: string; method: string; params: unknown[] };
type HostInHand = { syncCall(args: Args): unknown; bridge: BridgeImports };

export type Played = {
    /** What the cookie door at `app`'s host answers to a POST of `value`. */
    door: (app: string, value: string) => number;
    /** Every request that reached a cookie door, in order: the app of the host, the cookie named, whether a value came with it, the status answered. */
    posted: { app: string; name: unknown; valued: boolean; status: number }[];
    /** Who the key store has each app entered as. */
    entered: Record<string, string | undefined>;
    /** The tokens host:auth keeps, by user and app. */
    kept: Map<string, string>;
    /** A log-in signed anew for `user` at `app`: its token. Throws where no key signs. */
    signIn: (user: string, app: string) => string;
    /** What host:login meets once the cookie is set and before the log-in is recorded: throws, to play a plugin that fails there. */
    afterCookie: () => void;
    /** What host:auth posts in place of what it was handed: another value, or the door of another app's host. */
    posts: { value?: string; app?: string };
    /** Every `set-session` host:auth was called with: the user and the app. */
    asked: [string, string][];
};

/** A world in which every door takes every token, nobody is entered anywhere and nothing is kept. */
export const played = (): Played => {
    let signed = 0;
    return {
        door: () => 200,
        posted: [],
        entered: {},
        kept: new Map(),
        signIn: (user, app) => `made-up-session-${++signed}-of-${user}-at-${app}`,
        afterCookie: () => undefined,
        posts: {},
        asked: [],
    };
};

const keptAs = (user: string, app: string) => `${user} at ${app}`;

/** A plugin as the frame holds one: callable only between `instantiate` and `dispose`. */
class PlayedPlugin {
    private ready = false;
    constructor(
        readonly id: QualifiedPluginId,
        private readonly run: (intf: string | undefined, method: string, params: unknown[]) => unknown,
    ) {}
    async instantiate(): Promise<void> {
        this.ready = true;
    }
    dispose(): boolean {
        const was = this.ready;
        this.ready = false;
        return was;
    }
    call(intf: string | undefined, method: string, params: unknown[]): unknown {
        if (!this.ready) throw new PluginInvalid(this.id);
        return this.run(intf, method, params);
    }
    resourceCall(): never {
        throw new Error("a played plugin has no resources");
    }
    getJson(): string {
        return "{}";
    }
}

type Set = { getServiceContext(service: string): { plugins: { id: QualifiedPluginId }[]; hostInterface: HostInHand }; instantiateAll(): Promise<void> };

/**
 * THE REAL FRAME OVER THE PLAYED KEY STORE: a `Supervisor` whose preparation, in place of loading plugins from the
 * node, puts the played ones into its set and starts them (as the real one starts the system's plugins before it
 * asks them anything).
 */
export const frameOver = (world: Played): Supervisor => {
    const supervisor = new Supervisor();
    const inner = supervisor as unknown as { plugins: Set; getServiceStack(): string[] };
    /** The host interface of `service`'s plugins: the frame's own. */
    const host = (service: string): HostInHand => inner.plugins.getServiceContext(service).hostInterface;
    const ofHost = (plugin: string, method: string, params: unknown[]): Args => ({ service: "host", plugin, intf: plugin === "login" ? "admin" : "api", method, params });

    /** host:login's log-in (kept_token.rs `login`). */
    const login = (user: string, app: string): void => {
        const set = (token: string) => host("host").syncCall(ofHost("auth", "set-session", [user, app, token])) as boolean;
        const previous = world.entered[app] !== user ? world.entered[app] : undefined;
        const kept = world.kept.get(keptAs(user, app));
        if (!(kept !== undefined && set(kept)) && !set(world.signIn(user, app))) throw new Error(`Could not log ${user} in to ${app}: the network did not take the new sign-in. Nothing was changed.`);
        world.afterCookie();
        if (previous) world.kept.delete(keptAs(previous, app));
        world.entered[app] = user;
    };

    const plugins: PlayedPlugin[] = [
        new PlayedPlugin({ service: "host", plugin: "login-prompt" }, (intf, method, params) => {
            if (intf === "api" && method === "connect-account") return host("host").syncCall(ofHost("login", "login-to-app", [params[0], inner.getServiceStack()[0]]));
            throw new Error(`host:login-prompt is not played for ${intf ?? ""}.${method}`);
        }),
        new PlayedPlugin({ service: "host", plugin: "login" }, (intf, method, params) => {
            const [first, second] = params as string[];
            if (intf === "admin" && method === "login-to-app") return login(first, second);
            if (intf === "admin" && (method === "login-for" || method === "adopt-vault-account-for")) return login(second, first);
            throw new Error(`host:login is not played for ${intf ?? ""}.${method}`);
        }),
        new PlayedPlugin({ service: "host", plugin: "auth" }, (intf, method, params) => {
            if (intf !== "api" || method !== "set-session") throw new Error(`host:auth is not played for ${intf ?? ""}.${method}`);
            const [user, app, token] = params as string[];
            world.asked.push([user, app]);
            const url = host("host").syncCall(ofHost("client", "get-app-url", [world.posts.app ?? app])) as string;
            const body = `{"name": "SESSION", "value": "${world.posts.value ?? token}", "maxAge": 2592000, "httpOnly": true}`;
            const { status } = host("host").bridge["supervisor:bridge/intf"].sendRequest(
                { uri: `${url}/common/set-host-cookie`, method: "POST", headers: [{ key: "Content-Type", value: "application/json" }], body: { tag: "json", val: body } },
                true,
            );
            if (status >= 200 && status <= 299) {
                world.kept.set(keptAs(user, app), token);
                return true;
            }
            if (status !== 403) throw new Error(`The session of ${app} was not set: its host answered ${status}.`);
            if (world.kept.get(keptAs(user, app)) === token) world.kept.delete(keptAs(user, app));
            return false;
        }),
        new PlayedPlugin({ service: "host", plugin: "client" }, (intf, method, params) => {
            if (intf === "api" && method === "get-app-url") return originOf(String(params[0]));
            throw new Error(`host:client is not played for ${intf ?? ""}.${method}`);
        }),
        new PlayedPlugin({ service: "host", plugin: "accounts" }, (intf, method) => {
            if (intf === "api" && method === "get-current-user") return world.entered[inner.getServiceStack()[0]] ?? null;
            throw new Error(`host:accounts is not played for ${intf ?? ""}.${method}`);
        }),
    ];

    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async () => {
        for (const plugin of [...plugins, createTransactPlugin({ service: "transact", plugin: "admin" })]) {
            const held = inner.plugins.getServiceContext(plugin.id.service).plugins;
            if (!held.some((one) => one.id.service === plugin.id.service && one.id.plugin === plugin.id.plugin)) held.push(plugin);
        }
        await inner.plugins.instantiateAll();
    });
    return supervisor;
};

/**
 * THE BROWSER'S REQUEST, PLAYED: a POST to a cookie door is answered by `world.door` and kept in `world.posted`;
 * any other request is answered 200 with nothing.
 */
export const playDoors = (world: Played): void => {
    class PlayedXhr {
        status = 0;
        responseText = "";
        withCredentials = false;
        private method = "";
        private uri = "";
        open(method: string, uri: string) {
            this.method = method;
            this.uri = uri;
        }
        overrideMimeType() {}
        setRequestHeader() {}
        send(body: string | null) {
            const at = new URL(this.uri);
            if (this.method !== "POST" || at.pathname !== "/common/set-host-cookie") return void (this.status = 200);
            const app = at.hostname.split(".")[0];
            const said = JSON.parse(body ?? "null") as { name?: unknown; value?: unknown } | null;
            this.status = world.door(app, String(said?.value ?? ""));
            world.posted.push({ app, name: said?.name, valued: typeof said?.value === "string" && said.value !== "", status: this.status });
        }
        getResponseHeader() {
            return null;
        }
        getAllResponseHeaders() {
            return "content-length: 0\r\n";
        }
    }
    vi.stubGlobal("XMLHttpRequest", PlayedXhr);
};

/** The record's `apps` as it is kept now (app -> account); undefined: there is no record, or it names no app. */
export const recordedApps = (): Record<string, string> | undefined => (JSON.parse(window.localStorage.getItem(RECORD) ?? "null") as { apps?: Record<string, string> } | null)?.apps;
