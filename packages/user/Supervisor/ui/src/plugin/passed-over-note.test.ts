// A PLUGIN'S REQUEST WHOSE TOKEN THE NODE PASSED OVER IS TOLD TO THE SUPERVISOR (plugin-host.ts `sendRequestNow`,
// `Supervisor.tokenPassedOver`; gofractally/psibase#3440).
//
// A plugin's request goes out under the token host:auth keeps for the app, where it keeps one, and under the page's
// own session where the plugin set none. The node passes a token over that is no session any more, serves the
// request as one that came without it, and puts its sign on whatever answer that request gets (host/passed-over.ts):
// a 401 where nobody else pays, a 200 at a door that answers everybody. The code that sends the request has the
// answer's headers in hand, and says ONE WORD to the supervisor: the `Authorization` THE PLUGIN ITSELF set, and only
// where all of this holds:
//   - the request went to a host of this network;
//   - the plugin set an `Authorization` of its own (a request the page's own session was put on is the page's);
//   - the answer carries the sign, WHATEVER ITS STATUS (a bare 401 or 403 says nothing of a token: a request with no
//     token is refused so, and so does a service refuse in words of its own).
// What the supervisor does with the word is its own (supervisor.ts `authServices`). The plugin is handed the answer
// as it was: nothing of it changes.
//
// What is played here is the browser's request itself, through the call a plugin's request arrives by
// (`supervisor:bridge/intf` `send-request`): the headers it was sent under are kept, and the status and the
// `WWW-Authenticate` the page is handed are each test's.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { saveGuestSession } from "../guest-session";
import type { Supervisor } from "../supervisor";
import { PluginHost, chainMoved } from "./plugin-host";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';
/** The accounts service's query door on this network, and the same path at a host that is not of it. */
const INSIDE = "https://accounts.psibase.localhost/graphql";
const OUTSIDE = "https://accounts.example.com/graphql";
/** The token host:auth keeps, as the http plugin writes it on a request; and the page's own session's. */
const KEPT = "Bearer kept-token";
const PAGES = "Bearer page-token";

describe("what the supervisor is told of a plugin's request that the node refused", () => {
    /** What the node answers, set by each asking: the status, and the `WWW-Authenticate` the page is handed (null: none). */
    let node: { status: number; challenges: string | null };
    /** The `Authorization` each request left under, in order (undefined: none). */
    let left: (string | undefined)[];
    /** What the supervisor was told, in order. */
    let told: string[];

    /** The browser's request, played. */
    class PlayedXhr {
        status = node.status;
        responseText = "";
        withCredentials = false;
        private sent: Record<string, string> = {};
        open() {}
        overrideMimeType() {}
        setRequestHeader(name: string, value: string) {
            this.sent[name.toLowerCase()] = value;
        }
        send() {
            left.push(this.sent.authorization);
        }
        getResponseHeader(name: string) {
            return name.toLowerCase() === "www-authenticate" ? node.challenges : null;
        }
        getAllResponseHeaders() {
            return `content-length: 0\r\n${node.challenges === null ? "" : `www-authenticate: ${node.challenges}\r\n`}`;
        }
    }

    const doors = { checkOutgoing: () => undefined, pushAnswered: () => undefined, headForSigning: () => undefined };
    /** A supervisor that listens, and one that has no listener set. */
    const listening = { ...doors, tokenPassedOver: (authorization: string) => void told.push(authorization) } as unknown as Supervisor;
    const deaf = doors as unknown as Supervisor;

    /** A plugin's query to `uri` under `own` (undefined: it sets no `Authorization`), which the node answers so: the status the plugin is handed. */
    const asked = (uri: string, own: string | undefined, status: number, challenges: string | null, supervisor = listening): number => {
        node = { status, challenges };
        const headers = [{ key: "Content-Type", value: "application/json" }, ...(own === undefined ? [] : [{ key: "Authorization", value: own }])];
        const answer = new PluginHost(supervisor).bridge["supervisor:bridge/intf"].sendRequest({ uri, method: "POST", headers, body: { tag: "json", val: '{"query":"{ a }"}' } } as never, false);
        return (answer as { status: number }).status;
    };

    beforeEach(() => {
        window.location.href = "https://supervisor.psibase.localhost/";
        vi.stubGlobal("XMLHttpRequest", PlayedXhr);
        vi.spyOn(console, "error").mockImplementation(() => {});
        // (Nothing here is answered out of what a test before it was answered.)
        chainMoved();
        // THE PAGE HAS A SESSION OF ITS OWN, good for a day: it is put on a request the plugin set no token on.
        saveGuestSession({ token: "page-token", guest: "00", exp: Math.floor(Date.now() / 1000) + 86_400, publicKey: "", credentialId: "" });
        left = [];
        told = [];
    });
    afterEach(() => {
        window.localStorage.clear();
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("A REQUEST UNDER THE PLUGIN'S OWN TOKEN, REFUSED WITH THE SIGN: the supervisor is told once, with that token, and the plugin is handed the 401 as ever", () => {
        const status = asked(INSIDE, KEPT, 401, SIGN);
        expect({ status, left, told }).toEqual({ status: 401, left: [KEPT], told: [KEPT] });
    });

    it("the sign as one member beside another challenge: told the same", () => {
        asked(INSIDE, KEPT, 401, `Basic realm="up", ${SIGN}`);
        expect(told).toEqual([KEPT]);
    });

    it("A BARE 401 under the plugin's own token (a request with no token is refused so too): nothing is told", () => {
        const status = asked(INSIDE, KEPT, 401, null);
        expect({ status, left, told }).toEqual({ status: 401, left: [KEPT], told: [] });
    });

    it("THE SIGN WHERE THE PLUGIN SET NO TOKEN: the request left under the page's own session, and nothing is told", () => {
        const status = asked(INSIDE, undefined, 401, SIGN);
        expect({ status, left, told }).toEqual({ status: 401, left: [PAGES], told: [] });
    });

    it("A BARE 403 under the plugin's own token (the service's own word about the request): nothing is told", () => {
        const status = asked(INSIDE, KEPT, 403, null);
        expect({ status, left, told }).toEqual({ status: 403, left: [KEPT], told: [] });
    });

    it("THE SIGN ON A 200 (a door that answers everybody: the request was served as nobody's): the supervisor is told once, with that token, and the plugin is handed the 200 as ever", () => {
        const status = asked(INSIDE, KEPT, 200, SIGN);
        expect({ status, left, told }).toEqual({ status: 200, left: [KEPT], told: [KEPT] });
    });

    it("THE SIGN ON A 403: the supervisor is told once, with that token, and the plugin is handed the 403 as ever", () => {
        const status = asked(INSIDE, KEPT, 403, SIGN);
        expect({ status, left, told }).toEqual({ status: 403, left: [KEPT], told: [KEPT] });
    });

    it("A HOST OUTSIDE THE NETWORK that answers 401 with the sign: nothing is told", () => {
        const status = asked(OUTSIDE, KEPT, 401, SIGN);
        expect({ status, left, told }).toEqual({ status: 401, left: [KEPT], told: [] });
    });

    it("NO LISTENER SET: the plugin is handed the 401 as ever, and nothing is thrown", () => {
        expect(asked(INSIDE, KEPT, 401, SIGN, deaf)).toBe(401);
    });
});
