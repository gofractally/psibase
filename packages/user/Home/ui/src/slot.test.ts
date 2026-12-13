import { describe, expect, it } from "vitest";

import { leftWords, slotHello, slotLoaded, slotMade, slotWaited, type Slot } from "./slot";

const OWN = "https://notes.net.example";
const OTHER = "https://supervisor.net.example";

/** A run of what the dock sees of one frame. */
const run = (...steps: ("load" | "hello" | "other" | "waited")[]): Slot =>
    steps.reduce((slot, step) => (step === "load" ? slotLoaded(slot) : step === "waited" ? slotWaited(slot) : slotHello(slot, step === "hello" ? OWN : OTHER, OWN)), slotMade());

describe("what a slot may show", () => {
    it("shows nothing of a frame before its page has said hello, and says nothing yet", () => {
        expect(run().cover).toBe("wait");
        expect(run("load").cover).toBe("wait");
    });

    it("shows the frame once a document of the app's origin says hello, before its load or after", () => {
        expect(run("hello").cover).toBeUndefined();
        expect(run("hello", "load").cover).toBeUndefined();
        expect(run("load", "hello").cover).toBeUndefined();
    });

    it("says the page did not come up only when the wait runs out with no hello", () => {
        expect(run("load", "waited").cover).toBe("silent");
        // (A wait that ends after the hello, or before any load, changes nothing.)
        expect(run("hello", "load", "waited").cover).toBeUndefined();
        expect(run("load", "hello", "waited").cover).toBeUndefined();
        expect(run("waited").cover).toBe("wait");
    });

    it("covers the slot AT the load that comes with no hello after the first hello: no wait", () => {
        expect(run("hello", "load", "load").cover).toBe("left");
        expect(run("load", "hello", "load").cover).toBe("left");
        // (And the wait of the first load, still running, does not turn it into the other note.)
        expect(run("hello", "load", "load", "waited").cover).toBe("left");
    });

    it("keeps the slot shown when the page moves to another page of its own, which says hello", () => {
        expect(run("hello", "load", "hello", "load").cover).toBeUndefined();
        expect(run("hello", "load", "hello", "load", "hello", "load").cover).toBeUndefined();
        // (And the page after that one, which says nothing, is covered: one hello pays for one load.)
        expect(run("hello", "load", "hello", "load", "load").cover).toBe("left");
    });

    it("is not uncovered by a hello from another origin, before the first hello or after the page left", () => {
        expect(run("other").cover).toBe("wait");
        expect(run("load", "other").cover).toBe("wait");
        expect(run("load", "waited", "other").cover).toBe("silent");
        expect(run("hello", "load", "load", "other").cover).toBe("left");
        // (Nor does one count as the next load's hello.)
        expect(run("hello", "load", "other", "load").cover).toBe("left");
    });

    it("is uncovered again by a hello from the app's origin, and covered at the next load without one", () => {
        expect(run("hello", "load", "load", "hello").cover).toBeUndefined();
        expect(run("hello", "load", "load", "hello", "load").cover).toBe("left");
        // (A page that came up late, after the note: there after all.)
        expect(run("load", "waited", "hello").cover).toBeUndefined();
        expect(run("load", "waited", "hello", "load").cover).toBe("left");
    });

    it("says whose page left and offers the one press", () => {
        expect(leftWords("Notes")).toEqual({ said: "Notes's page left for another page.", press: "Reload Notes" });
    });
});
