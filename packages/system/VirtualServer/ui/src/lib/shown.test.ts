import { describe, expect, it } from "vitest";

import { type Shown, whenShown } from "./shown";

const page = (visible: boolean) => {
    const handlers = new Set<(visible: boolean) => void>();
    const made: Shown & { say(next: boolean): void; listeners(): number } = {
        visible: () => visible,
        onVisibility: (handler) => (handlers.add(handler), () => void handlers.delete(handler)),
        say: (next) => {
            visible = next;
            for (const handler of [...handlers]) handler(next);
        },
        listeners: () => handlers.size,
    };
    return made;
};
const settled = async (promise: Promise<void>) => {
    let done = false;
    void promise.then(() => (done = true));
    await new Promise((resolve) => setTimeout(resolve, 0));
    return done;
};

describe("whenShown: the page's repeated question of the node waits for the dock's word", () => {
    it("goes on at once while the page is shown, and listens for nothing", async () => {
        const shown = page(true);
        expect(await settled(whenShown(shown))).toBe(true);
        expect(shown.listeners()).toBe(0);
    });
    it("in the back it waits, whatever is said meanwhile, until the page is shown; then it stops listening", async () => {
        const back = page(false);
        const waiting = whenShown(back);
        expect(await settled(waiting)).toBe(false);
        back.say(false);
        expect(await settled(waiting)).toBe(false);
        back.say(true);
        expect(await settled(waiting)).toBe(true);
        expect(back.listeners()).toBe(0);
    });
});
