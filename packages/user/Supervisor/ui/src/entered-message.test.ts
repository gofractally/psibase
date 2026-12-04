// The one message a supervisor frame takes from a window that is not its
// page (entered-message.ts; gofractally/psibase#2390): only from this
// origin's own switching page, open as a top-level page, and only for a
// frame under a page of the app it names.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ENTERED, enteredMessage } from "./entered-message";

const ORIGIN = window.location.origin;
/** A window as the frame sees the sender: top-level or not, and where it is. */
const sender = (pathname = "/switch.html", origin = ORIGIN, top = true) => {
    const w: Record<string, unknown> = { location: { origin, pathname } };
    w.top = top ? w : {};
    return w as unknown as Window;
};
const event = (data: unknown, source: Window | null = sender(), origin = ORIGIN) => ({ data, source, origin }) as unknown as MessageEvent;
const message = (more: object = {}) => ({ type: ENTERED, v: 1, id: "1", app: "tokens2", ...more });
/** This frame is under a page (it has a parent that is not itself). */
const framed = () => vi.spyOn(window, "parent", "get").mockReturnValue({} as Window);

describe("the switching page's message to a supervisor frame", () => {
    afterEach(() => vi.restoreAllMocks());

    it("is taken from this origin's switching page, for a frame that serves the app", () => {
        framed();
        expect(enteredMessage(event(message({ statement: "s1.abc" })), () => ["tokens2"])).toEqual({ id: "1", app: "tokens2", statement: "s1.abc" });
        expect(enteredMessage(event(message()), () => ["tokens2"])).toEqual({ id: "1", app: "tokens2", statement: undefined });
    });

    it("is not taken from another origin, from a page of this origin that is not the switching page, from a frame, or from this frame's own page", () => {
        const parent = {} as Window;
        vi.spyOn(window, "parent", "get").mockReturnValue(parent);
        const serves = () => ["tokens2"];
        expect(enteredMessage(event(message(), sender(), "https://tokens2.example"), serves)).toBeUndefined();
        expect(enteredMessage(event(message(), sender("/switch.html", "https://evil.example")), serves)).toBeUndefined();
        expect(enteredMessage(event(message(), sender("/sign-in.html")), serves)).toBeUndefined();
        expect(enteredMessage(event(message(), sender("/switch.html", ORIGIN, false)), serves)).toBeUndefined();
        expect(enteredMessage(event(message(), parent), serves)).toBeUndefined();
        expect(enteredMessage(event(message(), null), serves)).toBeUndefined();
        // A window whose address cannot be read is another origin's.
        const unreadable = { get top() { return this; }, get location(): never { throw new Error("cross-origin"); } } as unknown as Window;
        expect(enteredMessage(event(message(), unreadable), serves)).toBeUndefined();
    });

    it("is not taken by a page that is not framed, for another app than the frame serves, or in any other form", () => {
        expect(enteredMessage(event(message()), () => ["tokens2"])).toBeUndefined();
        framed();
        expect(enteredMessage(event(message()), () => ["btcwallet"])).toBeUndefined();
        expect(enteredMessage(event(message({ v: 2 })), () => ["tokens2"])).toBeUndefined();
        expect(enteredMessage(event(message({ app: "Tokens2!" })), () => ["Tokens2!"])).toBeUndefined();
        expect(enteredMessage(event(message({ id: 7 })), () => ["tokens2"])).toBeUndefined();
        expect(enteredMessage(event({ type: "psibase/other", v: 1, id: "1", app: "tokens2" }), () => ["tokens2"])).toBeUndefined();
        // Something too long to be a statement is not handed on.
        expect(enteredMessage(event(message({ statement: "s1." + "a".repeat(500) })), () => ["tokens2"])?.statement).toBeUndefined();
    });
});
