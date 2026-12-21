// THE MADE-UP ROOMS KEEP A ROOM'S RULES THEMSELVES (./rooms-mock.ts), so that what the page offers and what a room
// takes can be told apart. The page hands them only a handle it made a handle of (../rooms.ts `asHandle`): what
// they do with one that is not is asked of them here, without the page.
import { describe, expect, it } from "vitest";

import { MockRooms } from "@/mock/rooms-mock";
import type { HandleIs } from "@/rooms";
import { NOON } from "@/test/fake-plugin";

describe("the made-up rooms", () => {
    it("take no handle a room cannot have: one with a capital or a space is said to be no handle, a room of it is not made, and one of a handle that is one is", async () => {
        const rooms = new MockRooms("alice", NOON, false);
        const said: HandleIs["is"][] = [];
        for (const handle of ["Chess", "chess club"]) rooms.handle(handle, (is) => said.push(is.is))();
        expect(said).toEqual(["bad", "bad"]);
        await expect(rooms.create({ name: "Walkers", handle: "Chess Club", about: "", picture: null })).rejects.toThrow("A handle is made of");
        await expect(rooms.create({ name: "Walkers", handle: "chess-club", about: "", picture: null })).resolves.toBe("chess-club");
    });

    it("take no message without text: one of spaces only is refused and is in no thread, and one with text is taken", async () => {
        const rooms = new MockRooms("alice", NOON, false);
        const held: number[] = [];
        const stop = rooms.thread("travel", (thread) => held.push(thread.messages.length));
        await expect(rooms.send("travel", "  ", null)).rejects.toThrow("A message has text");
        await rooms.send("travel", "Hello.", null);
        stop();
        expect(held).toEqual([held[0], held[0] + 1]);
    });
});
