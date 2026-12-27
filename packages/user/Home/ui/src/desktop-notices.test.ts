import { describe, expect, it, vi } from "vitest";
import { desktopNotices, type DesktopSink } from "./desktop-notices";
import { mentionGroups, mentionKey, type MentionSummary } from "./mention-groups";

function fixture() {
    const show = vi.fn<DesktopSink["show"]>(async () => {});
    const clear = vi.fn<DesktopSink["clear"]>(async () => {});
    const request = vi.fn<DesktopSink["request"]>(async () => "granted");
    let click!: (id: string) => void;
    const open = vi.fn(), fallback = vi.fn();
    const desktop = desktopNotices(open, fallback, onClick => {
        click = onClick;
        return { show, clear, request };
    });
    const deliver = vi.fn((item: MentionSummary) => desktop.update(item, true));
    const groups = mentionGroups(deliver);
    return { show, clear, click, open, fallback, request, desktop, deliver, groups };
}
const key = (v: number) => new Uint8Array(16).fill(v);

describe("per-room mention counts", () => {
    it("coalesces bursts, replaces quietly, isolates apps and rooms and ignores stale clicks", () => {
        const { groups, request, show, clear, open, click, desktop } = fixture();
        groups.add("talk", key(1), "alice");
        groups.add("talk", key(1), "bob");
        expect(show).not.toHaveBeenCalled();
        groups.flush();
        expect(request).not.toHaveBeenCalled();
        const id = show.mock.calls[0][0];
        expect(show.mock.calls[0]).toEqual([id, "@talk", "2 new mentions in a room", false]);
        groups.add("talk", key(1), "alice");
        groups.add("talk", key(2), "bob");
        groups.add("other", key(1), "alice");
        groups.flush();
        expect(show.mock.calls[1]).toEqual([id, "@talk", "3 new mentions in a room", true]);
        expect(new Set(show.mock.calls.map(row => row[0])).size).toBe(3);
        click(id);
        expect(open).toHaveBeenCalledWith("talk", key(1));
        groups.clear("talk", key(1), "alice");
        expect(show.mock.calls.at(-1)).toEqual([id, "@talk", "1 new mention in a room", true]);
        groups.clear("talk", key(1));
        expect(clear).toHaveBeenCalledWith(id);
        click(id);
        expect(open).toHaveBeenCalledTimes(1);
        groups.add("talk", key(1), "bob");
        groups.flush();
        expect(show.mock.calls.at(-1)![0]).not.toBe(id);
        desktop.reset();
        expect(clear).toHaveBeenCalledTimes(4);
    });
    it("cancels pending bursts on read and rejects text or invalid group keys", () => {
        const { groups, show, clear } = fixture();
        for (const invalid of [null, {}, [], "a".repeat(32), new Uint8Array(15), new Uint8Array(17)]) expect(mentionKey(invalid)).toBe(false);
        groups.add("talk", key(1), "bob");
        groups.clear("talk", key(1));
        groups.flush();
        expect(show).not.toHaveBeenCalled();
        expect(clear).not.toHaveBeenCalled();
    });
    it("falls back on denial but never resurrects a cleared group", async () => {
        const { groups, show, fallback, clear } = fixture();
        show.mockRejectedValue(new Error("disabled"));
        groups.add("talk", key(3), "bob");
        groups.flush();
        await Promise.resolve();
        expect(fallback).toHaveBeenCalledTimes(1);
        groups.add("talk", key(3), "bob");
        groups.flush();
        groups.drop();
        expect(clear).toHaveBeenCalledTimes(1);
        await Promise.resolve();
        expect(fallback).toHaveBeenCalledTimes(2);
        expect(fallback.mock.calls[1][0].count).toBe(0);
    });
});
