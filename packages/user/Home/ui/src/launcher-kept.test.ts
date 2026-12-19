import { describe, expect, it } from "vitest";

// (What can be an app's account is the dock's own word for it, as desk.ts gives it to `keptLayout`.)
import { isApp } from "./desk";
import { MAX_KEPT_APPS, keptLayout } from "./launcher-kept";

describe("the launcher's layout, as it is kept in the account's settings", () => {
    it("what was kept is taken as it was arranged: the pages, the folders with their names, in order", () => {
        const kept = { pages: [["tokens", { id: "f:1", name: "Money", apps: ["exchange", "invite"] }, "chat"], ["forum"]] };
        expect(keptLayout(kept, isApp)).toEqual(kept);
        // (Through the file and back: text.)
        expect(keptLayout(JSON.parse(JSON.stringify(kept)), isApp)).toEqual(kept);
    });
    it("what is not a layout is not taken: the key is left to its default", () => {
        for (const not of [undefined, null, "", "tokens", 7, [], ["tokens"], {}, { pages: "tokens" }, { pages: { 0: ["tokens"] } }]) expect(keptLayout(not, isApp), JSON.stringify(not)).toBeUndefined();
    });
    it("a layout nobody has arranged anything in is a layout: one empty page", () => {
        expect(keptLayout({ pages: [] }, isApp)).toEqual({ pages: [[]] });
    });
    it("only what can be an app's account is named, on a page or in a folder; a folder left empty goes", () => {
        expect(keptLayout({ pages: [["tokens", "Not An App", 7, "chat"], [{ id: "f:1", name: "Odd", apps: ["UPPER"] }], [{ id: "f:2", name: "Two", apps: ["forum", "x y", "mail"] }]] }, isApp)).toEqual({
            pages: [["tokens", "chat"], [{ id: "f:2", name: "Two", apps: ["forum", "mail"] }]],
        });
    });
    it("an app named twice stands once, where it was named first", () => {
        expect(keptLayout({ pages: [["tokens", "chat"], ["tokens", { id: "f:1", name: "Folder", apps: ["chat", "forum", "mail"] }]] }, isApp)).toEqual({ pages: [["tokens", "chat"], [{ id: "f:1", name: "Folder", apps: ["forum", "mail"] }]] });
    });
    it("a layout that names more apps than the bound is not taken", () => {
        const names = (count: number) => Array.from({ length: count }, (_, n) => `app${n}`);
        expect(keptLayout({ pages: [names(MAX_KEPT_APPS)] }, isApp)?.pages[0]).toHaveLength(MAX_KEPT_APPS);
        expect(keptLayout({ pages: [names(MAX_KEPT_APPS), ["one-more"]] }, isApp)).toBeUndefined();
        expect(keptLayout({ pages: [[{ id: "f:1", name: "Many", apps: names(MAX_KEPT_APPS + 1) }]] }, isApp)).toBeUndefined();
    });
});
