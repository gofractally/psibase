import { describe, expect, it } from "vitest";

import { type Rings, dockRinger } from "./dock-ring";

const setup = () => {
    const state = { visible: false, started: [] as { id: string; from: string; kind: string; answer: (value: string) => void }[], stopped: [] as string[], accepted: [] as [string, boolean][], declined: [] as string[] };
    const ringer = dockRinger({
        port: {
            visible: () => state.visible,
            start: (ring) => new Promise((answer) => state.started.push({ ...ring, answer })),
            stop: (id) => void state.stopped.push(id),
        },
        accept: (call, video) => void state.accepted.push([call, video]),
        decline: (call) => void state.declined.push(call),
    });
    return { state, ringer };
};
const line = (more: Partial<Rings> = {}): Rings => ({ call: "aa01", from: "alice", video: true, outgoing: false, state: "ringing-in", ...more });
const settle = () => new Promise((done) => setTimeout(done, 0));

describe("a call that rings while the page is not shown rings in the dock", () => {
    it("asks the dock once, with the call's id, the verified caller and the kind; Accept accepts the call here", async () => {
        const { state, ringer } = setup();
        ringer.see([line()]);
        ringer.see([line()]);
        expect(state.started.map(({ id, from, kind }) => ({ id, from, kind }))).toEqual([{ id: "aa01", from: "alice", kind: "video" }]);
        state.started[0].answer("accept");
        await settle();
        expect(state.accepted).toEqual([["aa01", true]]);
        expect(state.declined).toEqual([]);
    });
    it("Decline in the dock declines the call; a no of the dock's own does nothing to it and is not asked again", async () => {
        const { state, ringer } = setup();
        ringer.see([line({ video: false })]);
        expect(state.started[0].kind).toBe("voice");
        state.started[0].answer("decline");
        await settle();
        expect(state.declined).toEqual(["aa01"]);
        ringer.see([line({ call: "bb02" })]);
        state.started[1].answer("not-allowed");
        await settle();
        ringer.see([line({ call: "bb02" })]);
        expect(state.started).toHaveLength(2);
        expect(state.accepted).toEqual([]);
        expect(state.declined).toEqual(["aa01"]);
    });
    it("a shown page rings by its own sheet: the dock is not asked, and is told to stop when the page comes to be shown", () => {
        const { state, ringer } = setup();
        state.visible = true;
        ringer.see([line()]);
        expect(state.started).toEqual([]);
        state.visible = false;
        ringer.see([line(), line({ call: "cc03" })]);
        expect(state.started.map((s) => s.id)).toEqual(["aa01", "cc03"]);
        state.visible = true;
        ringer.see([line(), line({ call: "cc03" })]);
        expect(state.stopped.sort()).toEqual(["aa01", "cc03"]);
    });
    it("the call stopped ringing some other way (the caller gave up, another device answered): the dock is told to stop, and a late Decline declines nothing", async () => {
        const { state, ringer } = setup();
        ringer.see([line()]);
        ringer.see([line({ state: "ended" })]);
        expect(state.stopped).toEqual(["aa01"]);
        state.started[0].answer("decline");
        await settle();
        expect(state.declined).toEqual([]);
    });
    it("a call this device makes, or one that is on, asks nothing", () => {
        const { state, ringer } = setup();
        ringer.see([line({ outgoing: true, state: "ringing-out" }), line({ call: "dd04", state: "active" })]);
        expect(state.started).toEqual([]);
    });
});
