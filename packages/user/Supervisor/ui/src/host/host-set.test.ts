// THE FRAME KEEPS A HOST ONLY WHILE ONE OF ITS PAGES IS ON IT (host-set.ts). A change of the account in front is a
// change of host: the host of the account before must be forgotten and let go when its last page leaves, or its
// worker and every plugin instance it started stay for the frame's life (seen: three role hosts alive at the third
// role entered, and the plugin of the fourth could not be started for want of memory).
import { describe, expect, it } from "vitest";

import { hostSet, onePageEach } from "./host-set";

type Host = { key: string; n: number };
const made = () => {
    let n = 0;
    const released: Host[] = [];
    const set = hostSet<Host, { name: string }>((host) => void released.push(host));
    const make = (key: string) => async () => ({ key, n: ++n });
    return { set, make, released };
};
const turn = () => new Promise((r) => setTimeout(r, 0));

describe("the hosts a frame is on", () => {
    it("lets the role's host go when the page that was on it follows another account, and keeps the one in front", async () => {
        const { set, make, released } = made();
        const dock = { name: "dock" };
        const app = { name: "app" };
        await set.enter("ann", dock, make("ann"));
        const team = await set.enter("ann>team", app, make("ann>team"));
        expect(set.keys()).toEqual(["ann", "ann>team"]);
        // The person enters another role: the app's page follows.
        const union = await set.enter("ann>union", app, make("ann>union"));
        await turn();
        expect(set.keys()).toEqual(["ann", "ann>union"]);
        expect(released).toEqual([team]);
        // And back to themself: one host, the person's.
        const again = await set.enter("ann", app, make("ann"));
        await turn();
        expect(set.keys()).toEqual(["ann"]);
        expect(released).toEqual([team, union]);
        expect(again.n).toBe(1);
        expect(set.keyOf(app)).toBe("ann");
    });

    it("keeps a host while another page of the frame is still on it", async () => {
        const { set, make, released } = made();
        const one = { name: "one" };
        const two = { name: "two" };
        const host = await set.enter("ann>team", one, make("ann>team"));
        expect(await set.enter("ann>team", two, make("ann>team"))).toBe(host);
        set.leave(one);
        await turn();
        expect(released).toEqual([]);
        expect(set.keys()).toEqual(["ann>team"]);
        set.leave(two);
        await turn();
        expect(released).toEqual([host]);
        expect(set.keys()).toEqual([]);
    });

    it("starts the account anew when it is entered again after its host was let go", async () => {
        const { set, make, released } = made();
        const app = { name: "app" };
        const first = await set.enter("ann>team", app, make("ann>team"));
        set.leave(app);
        const second = await set.enter("ann>team", app, make("ann>team"));
        await turn();
        expect(released).toEqual([first]);
        expect(second).not.toBe(first);
    });

    it("lets go a host whose only page left while it was still being made", async () => {
        const { set, released } = made();
        const app = { name: "app" };
        let finish: (host: Host) => void = () => undefined;
        const entering = set.enter("ann>team", app, () => new Promise<Host>((r) => (finish = r)));
        set.leave(app);
        expect(set.keys()).toEqual([]);
        finish({ key: "ann>team", n: 1 });
        await entering;
        await turn();
        expect(released).toEqual([{ key: "ann>team", n: 1 }]);
    });

    it("does not keep a host that could not be made: the next page has it made again", async () => {
        const { set, make } = made();
        const app = { name: "app" };
        await expect(set.enter("ann", app, async () => Promise.reject(new Error("no")))).rejects.toThrow("no");
        await turn();
        expect(set.keys()).toEqual([]);
        expect(set.keyOf(app)).toBeUndefined();
        expect((await set.enter("ann", app, make("ann"))).key).toBe("ann");
    });
});

describe("one page for each host the pages are on", () => {
    it("is the first page found of each host, once a host; a page that is on no host yet is nobody's", () => {
        const [ann, team] = [{ key: "ann" }, { key: "ann>team" }];
        const pages = [
            { name: "entering", host: undefined },
            { name: "dock", host: ann },
            { name: "wallet", host: ann },
            { name: "board", host: team },
            { name: "shop", host: ann },
        ];
        expect(onePageEach(pages).map((page) => page.name)).toEqual(["dock", "board"]);
    });
});
