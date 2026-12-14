// @vitest-environment happy-dom
//
// THE PAGE'S OWN CONFIRM, with the real sheet and real presses, over a
// plugin that records what it was asked.
//
// THE FAULTS THIS CATCHES: a file replaced, deleted or made public by a
// call that left the page with no confirm pressed (the confirm skipped,
// answered for the person, taken as yes when closed, or pressed for
// another question); and a question that does not name the file.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";

import { type HostFile, type HostFiles, type HostsPlugin, NotConfirmed, READ, hostFiles } from "@/lib/host-files";

import { useConfirm } from "./confirm-sheet";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const DOMAIN = "files.example";
const file = (path: string, size: number, read = 0): HostFile => ({ path, size, cid: `id-${path}`, sealed_key: "", parts: [`p-${path}`], time_ms: 1, read, readers: [] });

/** The plugin, played: what it keeps, and every call it was given, in order. */
class Played implements HostsPlugin {
    kept: HostFile[] = [file("docs/plan.md", 18_400), file("docs/notes.txt", 900), file("films/launch.mp4", 1_000_000)];
    calls: string[] = [];
    async call(method: string, args: Record<string, unknown>): Promise<never> {
        this.calls.push(method);
        const answer = (): unknown => {
            switch (method) {
                case "files": return this.kept.map((f) => ({ ...f }));
                case "put_begin": return { upload: 7, part_size: 4, have: 0 };
                case "put_part": return true;
                case "put_end": return { cid: "new", parts: 1 };
                case "copy": return { cid: (args.file as HostFile).cid, parts: 1 };
                case "share": return 1;
                case "get_part": return "00";
                default: return null;
            }
        };
        return answer() as never;
    }
    /** The calls that lose something or cost the person: none may be made unconfirmed. */
    acted() {
        return this.calls.filter((c) => !["files", "get_part"].includes(c));
    }
}

let root: Root | undefined;
let store: HostFiles;
const Page = ({ plugin }: { plugin: Played }) => {
    const [confirm, sheet] = useConfirm("hosta");
    store = hostFiles(plugin, DOMAIN, confirm);
    return <div>{sheet}</div>;
};
const settle = async () => {
    for (let i = 0; i < 10; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const open = async (plugin: Played) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<Page plugin={plugin} />));
};
const at = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const sheetText = () => (at("confirm-sheet")?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (id: string) => {
    expect(at(id), id).toBeTruthy();
    await act(async () => { at(id)!.click(); });
    await settle();
};
/** How a call of the page ended: "done", "not confirmed", or "waiting" while the question is up. */
const outcome = (work: Promise<unknown>) => {
    const state = { now: "waiting" };
    work.then(() => (state.now = "done"), (e) => (state.now = e instanceof NotConfirmed ? "not confirmed" : `failed: ${e}`));
    return state;
};
afterEach(async () => {
    await act(async () => root?.unmount());
    document.body.innerHTML = "";
});

const BYTES = new Uint8Array([1, 2, 3, 4, 5, 6]);
/** Each thing that needs the person's yes: what the page calls, the question's words, and the plugin's calls after a yes. */
const CASES: { name: string; run: () => Promise<unknown>; says: RegExp[]; yes: string; then: string[] }[] = [
    { name: "a file put where one is kept", run: () => store.put("docs/plan.md", BYTES, true), says: [/^Replace docs\/plan\.md\?/, /files\.example \(18\.0 KB\)/, /gone for good/], yes: "Replace", then: ["put_begin", "put_part", "put_part", "put_end"] },
    { name: "a copy named where a file is kept", run: () => store.copy(file("docs/plan.md", 500)), says: [/^Replace docs\/plan\.md\?/, /gone for good/], yes: "Replace", then: ["copy"] },
    { name: "a file removed", run: () => store.remove("films/launch.mp4"), says: [/^Delete films\/launch\.mp4\?/, /no longer kept at files\.example/, /cannot be undone/], yes: "Delete", then: ["remove"] },
    { name: "a file made public", run: () => store.share("films/launch.mp4", READ.PUBLIC, []), says: [/^Make films\/launch\.mp4 public\?/, /You pay @hosta for the reads by people who are not signed in/], yes: "Make public", then: ["share"] },
    { name: "a folder made public", run: () => store.share("docs", READ.PUBLIC, []), says: [/^Make the 2 files in docs public\?/, /You pay @hosta for the reads by people who are not signed in/, /put into docs later are public too/], yes: "Make public", then: ["share"] },
];

describe("the page's own confirm", () => {
    for (const c of CASES) {
        it(`${c.name}: nothing is asked of the plugin until the person presses the button that does it`, async () => {
            const plugin = new Played();
            await open(plugin);
            const state = outcome(c.run());
            await settle();
            // THE QUESTION IS UP, names the file, and NOTHING has been done: however long nobody answers.
            for (const says of c.says) expect(sheetText()).toMatch(says);
            expect(at("confirm-yes")!.textContent).toBe(c.yes);
            expect(document.activeElement === at("confirm-yes")).toBe(false);
            await settle();
            expect([state.now, plugin.acted()]).toEqual(["waiting", []]);
            await press("confirm-yes");
            expect([state.now, plugin.acted()]).toEqual(["done", c.then]);
            expect(at("confirm-sheet")).toBeNull();
        });
        it(`${c.name}: "Cancel", a press beside the sheet, and Escape are each a no, and nothing is done`, async () => {
            for (const no of ["cancel", "beside", "escape"]) {
                const plugin = new Played();
                await open(plugin);
                const state = outcome(c.run());
                await settle();
                if (no === "cancel") await press("confirm-no");
                else if (no === "beside") await press("confirm-sheet");
                else {
                    await act(async () => { at("confirm-sheet")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
                    await settle();
                }
                expect([no, state.now, plugin.acted()]).toEqual([no, "not confirmed", []]);
                await act(async () => root?.unmount());
            }
        });
    }

    it("a yes is for the question it was pressed on: what is asked while a question is up is answered no", async () => {
        const plugin = new Played();
        await open(plugin);
        const first = outcome(store.remove("docs/notes.txt"));
        await settle();
        const second = outcome(store.remove("films/launch.mp4"));
        await settle();
        expect(sheetText()).toMatch(/^Delete docs\/notes\.txt\?/);
        expect([first.now, second.now]).toEqual(["waiting", "not confirmed"]);
        await press("confirm-yes");
        expect([first.now, plugin.acted()]).toEqual(["done", ["remove"]]);
    });

    it("what loses nothing and costs the person nothing is not asked about", async () => {
        const plugin = new Played();
        await open(plugin);
        await store.put("docs/new.txt", BYTES, true);
        await store.copy(file("copied/new.bin", 500));
        await store.share("docs", READ.SIGNED_IN, []);
        await store.share("docs/plan.md", READ.LIST, ["bob"]);
        await store.share("docs", READ.ALONE, []);
        await store.remove("nothing/there.txt");
        expect(at("confirm-sheet")).toBeNull();
        expect(plugin.acted()).toEqual(["put_begin", "put_part", "put_part", "put_end", "copy", "share", "share", "share"]);
    });

    it("only `true` is a yes", async () => {
        const plugin = new Played();
        for (const answer of [false, undefined, null, 1, "yes", {}]) {
            const files = hostFiles(plugin, DOMAIN, async () => answer as boolean);
            await expect(files.remove("docs/plan.md")).rejects.toBeInstanceOf(NotConfirmed);
            await expect(files.put("docs/plan.md", BYTES, false)).rejects.toBeInstanceOf(NotConfirmed);
            await expect(files.share("docs", READ.PUBLIC, [])).rejects.toBeInstanceOf(NotConfirmed);
        }
        expect(plugin.acted()).toEqual([]);
    });
});
