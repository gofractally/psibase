// A SESSION THE KEY STORE SETS AT AN APP'S HOST GETS ITS LINE IN THE SIGN-IN PAGES' RECORD, BY THIS FRAME
// (gofractally/psibase#3742).
//
// THE RECORD (sign-in/device.ts: `apps`, app -> account) is what the dock's sign-out reads to know which apps'
// sessions to end for the account that leaves (./sign-out.ts `enteredIn`). A session that has no line there is left
// standing by that sign-out: the app's host goes on answering as the account. The line was written by hand, by each
// page beside its own call of the plugins (the sign-in pages, the switching page, and this frame for an app the dock
// shows), and so by nobody for a caller that wrote none: `host`'s own page that connects an account (host:login
// `login-to-app`) made a session the dock's sign-out never ended.
//
// THE ONE RULE, held where no caller passes it by. Whichever export of host:login is called, a session is set by ONE
// request: the key store's own `set-session` (host:auth) posts the token to the node's cookie door at the app's host,
// and every request of a plugin leaves through this frame (plugin/plugin-host.ts `sendRequest`). WHERE THE NODE
// ANSWERED THAT REQUEST 2xx, THE RECORD SAYS THE APP IS ENTERED AS THE ACCOUNT, there and then: before the plugin has
// the answer in hand, so that nothing later is waited for. A plugin that fails after the cookie was set, a call that
// is cut off to be made again, a frame that is gone before its call ended: the line is written all the same. A line
// with no session behind it costs the sign-out one request and ends nothing that stands; a session with no line is
// the fault.
//
// WHOSE THE SESSION IS, is the key store's word: the account host:login names to host:auth IN THE VERY CALL that
// posts (`set-session(user, app, token)`, which this frame carries from one plugin to the other: supervisor.ts
// `call`). Never the request's (it names no account), never the token's text (it is not read here: the posted value
// is only compared with the one the key store handed over), and never what a page says.
//   - `sessionCallOf`: the call this frame is carrying IS that one: host:auth's `api` `set-session`, called by a
//     plugin of `host` itself (the plugin's own check, `check_caller(&["host"])`, held here too), with three texts.
//   - `sessionSet`: a request answered while that call is the one on top SET ITS SESSION: a POST to the cookie door
//     of the host of the call's app, whose body names the session cookie with the call's very token, answered 2xx.
// Any other request says nothing: a plugin's own POST to that door (outside such a call, or of another value, or to
// another host) writes no line and takes none away, whatever the node answered.
//
// NOT FOR THIS HOST'S OWN SESSION (`SUPERVISOR_APP`): the sign-in pages sign this host in as every account they bring
// to the browser, the record never lists it, and the dock's sign-out ends it whatever the record says (./sign-out.ts).
// AND NONE FOR ONE OF THE NODE'S OWN SERVICES: the record's writer records none (sign-in/device-store.ts
// `rememberChoice`), and host:login refuses such a log-in before anything is posted.
//
// ONLY THIS DIRECTION. A session that is ended by a plugin (`clear-session`: the same door, an empty value) leaves its
// line as it was: a line taken away on a wrong belief would be the fault again.
//
// THE PLUGIN'S SIDE IS MIRRORED BY NAME AND BY ORDER (the constants below, each naming the file it mirrors): change
// both or neither. A change there alone stops the line being written and fails nothing here.
import type { HttpRequest, HttpResponse } from "../host-interface";
import { SUPERVISOR_APP, serviceFromOrigin } from "./origin";

/** The key store's plugin that sets a session, and its function. Mirrors `set-session`, packages/user/Host/plugin/auth/wit/world.wit. */
const SETS = { service: "host", plugin: "auth", intf: "api", method: "set-session" } as const;
/** The service whose plugins may call it. Mirrors `check_caller(&["host"], ...)` in `set_session`, packages/user/Host/plugin/auth/src/lib.rs. */
const CALLED_BY = "host";
/** The node's door that sets one of a host's cookies. Mirrors `SET_HOST_COOKIE_PATH`, packages/user/Host/plugin/auth/src/cookie.rs. */
const COOKIE_DOOR = "/common/set-host-cookie";
/** The cookie that is a host's session. Mirrors `session_cookie`, the same file. */
const SESSION = "SESSION";

/** The key store's call that sets a session, as this frame carries it: the arguments of `set-session`, in its order. */
export type SessionCall = { user: string; app: string; token: string };

/**
 * `args`, called by a plugin of the service `caller`, AS THE KEY STORE'S OWN `set-session`; undefined: it is any
 * other call (another plugin or function, a caller that is not `host`'s, arguments that are not three texts).
 * AND A CALL THAT NAMES NO ACCOUNT OR NO TOKEN IS NONE: the empty name is the record's word for an app that was
 * LEFT (a line written with it would take the app's line away), and an empty value is how the cookie door is asked
 * to take a cookie away.
 */
export const sessionCallOf = (caller: string | undefined, args: { service: string; plugin: string; intf?: string; method: string; params: unknown[] }): SessionCall | undefined => {
    if (caller !== CALLED_BY || args.service !== SETS.service || args.plugin !== SETS.plugin || args.intf !== SETS.intf || args.method !== SETS.method) return undefined;
    const [user, app, token] = args.params;
    if (args.params.length !== 3 || typeof user !== "string" || typeof app !== "string" || typeof token !== "string" || !user || !token) return undefined;
    return { user, app, token };
};

/**
 * THE SESSION THE NODE SET, where `req`, answered `response` while `call` was the call on top, set one: the app and
 * the account the record is to name for it. Undefined: no line is written (the header says for which requests).
 * (`mine` is this document's origin; given only by tests.)
 */
export const sessionSet = (call: SessionCall | undefined, req: HttpRequest, response: HttpResponse, mine: string = window.origin): { app: string; account: string } | undefined => {
    if (!call || call.app === SUPERVISOR_APP) return undefined;
    if (response.status < 200 || response.status > 299 || req.method.toString().toUpperCase() !== "POST") return undefined;
    try {
        const at = new URL(req.uri);
        // (The app of the host that was asked, as this frame reads every host: the call's own app, or nothing is known.)
        if (at.pathname !== COOKIE_DOOR || serviceFromOrigin(at.origin, mine) !== call.app) return undefined;
        const said = typeof req.body?.val === "string" ? (JSON.parse(req.body.val) as { name?: unknown; value?: unknown } | null) : null;
        return said?.name === SESSION && said.value === call.token ? { app: call.app, account: call.user } : undefined;
    } catch {
        return undefined;
    }
};
