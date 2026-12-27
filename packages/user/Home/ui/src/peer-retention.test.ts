import { describe, expect, it } from "vitest";
import { retainedPages } from "./peer-retention";

function fixture() {
    const frames = new Set<string>();
    const launched: string[] = [];
    const dropped: string[] = [];
    const desk: { front?: string } = {};
    const control = retainedPages({
        front: () => desk.front,
        open: app => frames.has(app),
        launch(app) { frames.add(app); launched.push(app); },
        drop(app) { frames.delete(app); dropped.push(app); },
    });
    return { frames, launched, dropped, desk, control };
}

describe("retained app pages", () => {
    it("starts one hidden page per approved app without changing focus or duplicating an open app", () => {
        const { control, desk, frames, launched, dropped } = fixture();
        desk.front = "calendar";
        frames.add("calendar");
        frames.add("notes");
        control.sync(["calendar", "discuss"]);
        control.sync(["calendar", "discuss"]);
        expect(launched).toEqual(["discuss"]);
        expect(desk.front).toBe("calendar");
        control.sync(["calendar"]);
        expect(dropped).toEqual(["discuss"]);
        expect([...frames]).toEqual(["calendar", "notes"]);
    });
    it("honors a manual close across reconnects and resumes on the next explicit open", () => {
        const { control, desk, frames, launched } = fixture();
        control.sync(["discuss"]);
        control.closed("discuss");
        frames.delete("discuss");
        control.sync(["discuss"]);
        expect(frames.size).toBe(0);
        frames.add("discuss");
        desk.front = "discuss";
        control.seen();
        desk.front = undefined;
        control.seen();
        control.sync(["discuss"]);
        expect(launched).toEqual(["discuss"]);
        control.sync([]);
        expect(frames.size).toBe(0);
        control.sync(["discuss"]);
        expect(launched).toEqual(["discuss", "discuss"]);
    });
    it("leaves the foreground page until hidden and ignores the previous session's close", () => {
        const { control, desk, frames, dropped } = fixture();
        desk.front = "mail";
        frames.add("mail");
        control.sync(["mail"]);
        control.sync([]);
        control.seen();
        expect(dropped).toEqual([]);
        desk.front = undefined;
        control.seen();
        expect(dropped).toEqual(["mail"]);
        control.sync(["mail"]);
        control.closed("mail");
        frames.clear();
        control.clear();
        control.sync(["mail"]);
        expect(frames.has("mail")).toBe(true);
    });
});
