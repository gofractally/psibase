// THE DOOR ANSWERS A PAGE'S MESSAGE THAT IS NOT WELL MADE (window-messaging.ts `heardCall`, `heardGetJson`,
// `heardPreload`).
//
// A page's call, its request for a plugin's interface and its request to load plugins are messages, and what stands
// in them is the page's. A message is WELL MADE where its id is text, and
//   - a call names its service, its plugin and its method as text, its interface as text or not at all, and gives
//     its parameters as a list (common-lib `isQualifiedFunctionCallArgs`);
//   - a request for a plugin's interface has a payload;
//   - a request to load plugins has a payload whose plugins are a list.
// One that is not is NOT handed on: the page is answered at once, under the id as it was given, with a refusal in
// the host's words, sent to the window above at the message's own origin, so that the page does not wait for an
// answer that never comes. One that is well made is handed on as ever (a call with its interface and its method in
// the kebab form), and the door waits for it as whoever handed it the message waits for the door.
import { FUNCTION_CALL_REQUEST, FUNCTION_CALL_RESPONSE, GET_JSON_REQUEST } from "@psibase/common-lib/messaging";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { heardCall, heardGetJson, heardPreload } from "./window-messaging";

/** The page that sends the message. */
const ORIGIN = "https://shop.psibase.localhost";
const WELL = { service: "shop", plugin: "plugin", intf: "api", method: "buy", params: [1] };
const SHOP = { service: "shop", plugin: "plugin" };
const PRELOAD = "PRE_LOAD_PLUGINS_REQUEST";

/** The host's refusal of a message that is not well made, in the words for that kind of message. */
const refusal = (message: string) => ({ name: "PluginErrorObject", pluginId: { service: "host", plugin: "messages" }, message });
const CALL_REFUSED = refusal(
    "Call refused: it is not well made. A call has an id that is text, names its service, its plugin and its method as text, its interface as text or not at all, and gives its parameters as a list.",
);
const GET_JSON_REFUSED = refusal("Request refused: it is not well made. A request for a plugin's interface has an id that is text, and a payload.");
const PRELOAD_REFUSED = refusal("Request refused: it is not well made. A request to load plugins has an id that is text, and a payload that gives the plugins as a list.");

/** The page's message, as the frame hears it. */
const message = (data: unknown) => ({ origin: ORIGIN, data }) as MessageEvent;
/** `WELL` without one of its members. */
const without = (member: keyof typeof WELL) => Object.fromEntries(Object.entries(WELL).filter(([name]) => name !== member));

describe("a page's message at the door", () => {
    let posted: ReturnType<typeof vi.fn>;
    /** Who the door hands a message that is well made: it answers when it is done, which in these rows is never. */
    let handler: ReturnType<typeof vi.fn>;

    beforeEach(() => {
        posted = vi.fn();
        vi.spyOn(window.parent, "postMessage").mockImplementation(posted);
        handler = vi.fn(() => new Promise<void>(() => undefined));
    });
    afterEach(() => {
        vi.restoreAllMocks();
    });

    it.each([
        { why: "no args", id: "call-1", call: {} },
        { why: "args that are null", id: "call-1", call: { args: null } },
        { why: "args that are text", id: "call-1", call: { args: "shop" } },
        { why: "no method", id: "call-1", call: { args: without("method") } },
        { why: "a method that is a number", id: "call-1", call: { args: { ...WELL, method: 7 } } },
        { why: "an interface that is a list", id: "call-1", call: { args: { ...WELL, intf: ["api"] } } },
        { why: "an interface that is null", id: "call-1", call: { args: { ...WELL, intf: null } } },
        { why: "a service that is no text", id: "call-1", call: { args: { ...WELL, service: 7 } } },
        { why: "no plugin", id: "call-1", call: { args: without("plugin") } },
        { why: "no parameters", id: "call-1", call: { args: without("params") } },
        { why: "parameters that are text", id: "call-1", call: { args: { ...WELL, params: "1" } } },
        { why: "an id that is a number", id: 7, call: { args: WELL } },
        { why: "no id", id: undefined, call: { args: WELL } },
    ])("A CALL THAT IS NOT WELL MADE ($why) is not handed on: the page is answered at once under the id as given, with the host's refusal", ({ id, call }) => {
        const went = heardCall(message({ type: FUNCTION_CALL_REQUEST, id, ...call }), handler);
        // FAULT CAUGHT: the call is handed on as it stands; or the door fails on it and the page is never answered;
        // or the answer goes under another id, to another origin, or in other words.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls, went }).toEqual({
            handedOn: [],
            answered: [[{ type: FUNCTION_CALL_RESPONSE, id, result: CALL_REFUSED }, ORIGIN]],
            went: undefined,
        });
    });

    it.each([
        { why: "with an interface", args: { ...WELL, intf: "someApi", method: "buyOne" }, handed: { ...WELL, intf: "some-api", method: "buy-one" } },
        { why: "with no interface", args: { ...without("intf"), method: "buyOne" }, handed: { ...without("intf"), intf: undefined, method: "buy-one" } },
    ])("A CALL THAT IS WELL MADE ($why) is handed on with its page, its id, its floor, and its names in the kebab form; the door answers nothing itself, and waits for it", ({ args, handed }) => {
        const went = heardCall(message({ type: FUNCTION_CALL_REQUEST, id: "call-1", args, atLeast: 7 }), handler);
        // FAULT CAUGHT: a call that is well made is refused; or it is handed on with other names, another id or no floor.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls }).toEqual({ handedOn: [[ORIGIN, "call-1", handed, 7]], answered: [] });
        // FAULT CAUGHT: the door does not wait for the call, so that the next message is heard beside it.
        expect(went).toBe(handler.mock.results[0].value);
    });

    it.each([
        { why: "no payload", id: "ask-1", request: {} },
        { why: "a payload that is null", id: "ask-1", request: { payload: null } },
        { why: "a payload that is text", id: "ask-1", request: { payload: "shop:plugin" } },
        { why: "an id that is a number", id: 7, request: { payload: { plugin: SHOP } } },
        { why: "no id", id: undefined, request: { payload: { plugin: SHOP } } },
    ])("A REQUEST FOR A PLUGIN'S INTERFACE THAT IS NOT WELL MADE ($why) is not handed on: the page is answered at once under the id as given, with the host's refusal", ({ id, request }) => {
        const went = heardGetJson(message({ type: GET_JSON_REQUEST, id, ...request }), handler);
        // FAULT CAUGHT: the request is handed on as it stands; or the door fails on it and the page is never answered.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls, went }).toEqual({
            handedOn: [],
            answered: [[{ type: FUNCTION_CALL_RESPONSE, id, result: GET_JSON_REFUSED }, ORIGIN]],
            went: undefined,
        });
    });

    it("A REQUEST FOR A PLUGIN'S INTERFACE THAT IS WELL MADE is handed on with its page, its id and its plugin; the door answers nothing itself, and waits for it", () => {
        const went = heardGetJson(message({ type: GET_JSON_REQUEST, id: "ask-1", payload: { plugin: SHOP } }), handler);
        // FAULT CAUGHT: a request that is well made is refused; or it is handed on with another id or another plugin.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls }).toEqual({ handedOn: [[ORIGIN, "ask-1", SHOP]], answered: [] });
        // FAULT CAUGHT: the door does not wait for the request.
        expect(went).toBe(handler.mock.results[0].value);
    });

    it.each([
        { why: "no payload", id: "load-1", request: {} },
        { why: "a payload that is null", id: "load-1", request: { payload: null } },
        { why: "no plugins", id: "load-1", request: { payload: {} } },
        { why: "plugins that are text", id: "load-1", request: { payload: { plugins: "shop:plugin" } } },
        { why: "plugins that are one plugin", id: "load-1", request: { payload: { plugins: SHOP } } },
        { why: "an id that is a number", id: 7, request: { payload: { plugins: [SHOP] } } },
        { why: "no id", id: undefined, request: { payload: { plugins: [SHOP] } } },
    ])("A REQUEST TO LOAD PLUGINS THAT IS NOT WELL MADE ($why) is not handed on: the page is answered at once under the id as given, with the host's refusal", ({ id, request }) => {
        const went = heardPreload(message({ type: PRELOAD, id, ...request }), handler);
        // FAULT CAUGHT: the request is handed on as it stands; or the door fails on it and the page is never answered.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls, went }).toEqual({
            handedOn: [],
            answered: [[{ type: FUNCTION_CALL_RESPONSE, id, result: PRELOAD_REFUSED }, ORIGIN]],
            went: undefined,
        });
    });

    it("A REQUEST TO LOAD PLUGINS THAT IS WELL MADE is handed on with its page, its id and its list; the door answers nothing itself, and waits for it", () => {
        const went = heardPreload(message({ type: PRELOAD, id: "load-1", payload: { plugins: [SHOP] } }), handler);
        // FAULT CAUGHT: a request that is well made is refused; or it is handed on with another id or another list.
        expect({ handedOn: handler.mock.calls, answered: posted.mock.calls }).toEqual({ handedOn: [[ORIGIN, "load-1", [SHOP]]], answered: [] });
        // FAULT CAUGHT: the door does not wait for the request.
        expect(went).toBe(handler.mock.results[0].value);
    });
});
