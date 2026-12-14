import { describe, expect, it } from "vitest";

import { type Pausable, pauseWhileHidden } from "./shown";

/** The dock's word, said by the test: nothing of a document is in it. */
const dock = () => {
    const handlers = new Set<(visible: boolean) => void>();
    return {
        onVisibility: (handler: (visible: boolean) => void) => {
            handlers.add(handler);
            return () => void handlers.delete(handler);
        },
        say: (visible: boolean) => handlers.forEach((h) => h(visible)),
        listeners: () => handlers.size,
    };
};

const miner = (was: { wanted: boolean; keepGoing: boolean; running: boolean }) => {
    const did: string[] = [];
    const m: Pausable = {
        wanted: () => was.wanted,
        keepGoing: () => was.keepGoing,
        running: () => was.running,
        pause: () => ((was.running = false), void did.push("pause")),
        resume: () => ((was.running = true), void did.push("resume")),
    };
    return { m, did, was };
};

describe("the miner while its page is not shown", () => {
    // FAULT: the page goes by `document.hidden`, which in the dock's frame behind another app still says the
    // page is seen: the miner hashes in the back. Here only the dock speaks.
    it("pauses when the dock says the page is in the back, and goes on when it is in front again", () => {
        const page = dock();
        const { m, did } = miner({ wanted: true, keepGoing: false, running: true });
        pauseWhileHidden(page, m);
        page.say(false);
        expect(did).toEqual(["pause"]);
        page.say(true);
        expect(did).toEqual(["pause", "resume"]);
    });

    it("keeps going in the back where the person chose that", () => {
        const page = dock();
        const { m, did } = miner({ wanted: true, keepGoing: true, running: true });
        pauseWhileHidden(page, m);
        page.say(false);
        page.say(true);
        expect(did).toEqual([]);
    });

    // FAULT: a miner nobody started is started by the page's coming to the front.
    it("starts nothing that was not started, and stops following when told", () => {
        const page = dock();
        const { m, did, was } = miner({ wanted: false, keepGoing: false, running: false });
        const stop = pauseWhileHidden(page, m);
        page.say(false);
        page.say(true);
        expect(did).toEqual([]);
        stop();
        expect(page.listeners()).toBe(0);
        was.wanted = true;
        page.say(true);
        expect(did).toEqual([]);
    });
});
