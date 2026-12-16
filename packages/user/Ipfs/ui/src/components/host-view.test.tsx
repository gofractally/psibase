// @vitest-environment happy-dom
//
// A HOST'S FILES IN THE SHIPPED PAGE: the real view and the real page over
// a played plugin that keeps files and records every call, and a played
// dock. Presses are real presses on what is drawn.
//
// THE FAULTS THIS CATCHES are named at each test.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { type HostFile, type HostsPlugin, type MyHost } from "@/lib/host-files";
import { FakePlugin } from "@/test/fake-plugin";

import { App } from "../app";
import { HostView, type Reach } from "./host-view";

import { fromHex, toHex } from "@psibase/host-stores";

vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => {} }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const HOSTS: MyHost[] = [
    { account: "hosta", name: "Host A", domain: "files.example" },
    { account: "harbour", name: "", domain: "keep.harbour.example" },
];
const bytesOf = (size: number, seed: number) => Uint8Array.from({ length: size }, (_, i) => (i * 7 + seed) & 255);
const PART = 4;

type Kept = HostFile & { bytes: Uint8Array };
const kept = (path: string, bytes: Uint8Array, sealed: boolean, read = 0, readers: string[] = []): Kept => ({
    path, size: bytes.length, cid: `id-${path}`, sealed_key: sealed ? "aa" : "", time_ms: 1, read, readers, bytes,
    parts: Array.from({ length: Math.ceil(bytes.length / PART) }, (_, i) => `p${i}`),
});

/** The plugin, played: it keeps what it is given, and records every call with its arguments, in order. */
class Played implements HostsPlugin {
    files: Kept[] = [
        kept("docs/plan.md", bytesOf(10, 1), true, 2),
        kept("films/launch.mp4", bytesOf(9, 2), false, 1),
        kept("photos/harbour.jpg", bytesOf(6, 3), false, 3, ["bob", "carol"]),
        kept("taxes.pdf", bytesOf(5, 4), true),
    ];
    calls: { method: string; args: Record<string, unknown> }[] = [];
    begun = new Map<number, { path: string; sealed: boolean; parts: Uint8Array[] }>();
    failing: Record<string, string> = {};
    async call(method: string, args: Record<string, unknown>): Promise<never> {
        this.calls.push({ method, args });
        await Promise.resolve();
        if (this.failing[method]) throw new Error(this.failing[method]);
        const answer = (): unknown => {
            switch (method) {
                case "mine": return HOSTS;
                case "files": return this.files.map(({ bytes: _, ...file }) => ({ ...file }));
                case "put_begin": {
                    const upload = this.begun.size + 1;
                    this.begun.set(upload, { path: args.path as string, sealed: args.sealed as boolean, parts: [] });
                    return { upload, part_size: PART, have: 0 };
                }
                case "put_part": this.begun.get(args.upload as number)!.parts.push(fromHex(args.bytes as string)); return true;
                case "put_end": {
                    const { path, sealed, parts } = this.begun.get(args.upload as number)!;
                    const bytes = Uint8Array.from(parts.flatMap((part) => [...part]));
                    const old = this.files.find((file) => file.path === path);
                    this.files = [...this.files.filter((file) => file.path !== path), kept(path, bytes, sealed, old?.read, old?.readers)];
                    return { cid: "new", parts: parts.length };
                }
                case "get_part": {
                    const file = this.files.find((one) => one.path === args.path)!;
                    const index = args.index as number;
                    return toHex(file.bytes.subarray(index * PART, (index + 1) * PART));
                }
                case "remove": this.files = this.files.filter((file) => file.path !== args.path); return null;
                case "share": {
                    let count = 0;
                    for (const file of this.files)
                        if (file.path === args.path || file.path.startsWith(`${args.path}/`)) {
                            file.read = args.read as number;
                            file.readers = args.readers as string[];
                            count++;
                        }
                    return count;
                }
                default: return null;
            }
        };
        return answer() as never;
    }
    /** The calls made, by name; `but`: these left out. */
    made(...but: string[]) {
        return this.calls.map((call) => call.method).filter((method) => !but.includes(method));
    }
    last(method: string) {
        return this.calls.filter((call) => call.method === method).at(-1)?.args;
    }
}

/** The dock, played: what the account's settings say of each domain, what the person answers when asked, and what it was asked. */
class Dock implements Reach {
    asked: { domain: string; ask: boolean }[] = [];
    constructor(public allowed: Set<string>, public answer = true, public refuse?: { reason: string; message: string }) {}
    async allow(domain: string, options: { ask?: boolean } = {}) {
        this.asked.push({ domain, ask: options.ask === true });
        if (this.refuse) throw Object.assign(new Error(this.refuse.message), { reason: this.refuse.reason });
        if (options.ask && this.answer) this.allowed.add(domain);
        return this.allowed.has(domain);
    }
}

let root: Root | undefined;
const saved: { name: string; bytes: number[] }[] = [];
const settle = async () => {
    for (let i = 0; i < 40; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const mount = async (node: React.ReactNode) => {
    const el = document.createElement("div");
    document.body.append(el);
    root = createRoot(el);
    await act(async () => root!.render(node));
    await settle();
};
const view = (plugin: Played, dock: Reach, host = HOSTS[0]) =>
    mount(<HostView plugin={plugin} reach={dock} host={host} onSave={(parts, name) => saved.push({ name, bytes: parts.flatMap((part) => [...part]) })} />);
const all = (id: string, within: ParentNode = document) => Array.from(within.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const at = (id: string, within: ParentNode = document) => all(id, within)[0];
const fileRow = (path: string) => all("host-file").find((row) => row.dataset.path === path)!;
const text = (el: Element | undefined | null) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (el: Element | undefined | null) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const choose = async (input: HTMLElement, files: File[]) => {
    Object.defineProperty(input, "files", { value: files, configurable: true });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
};
const typed = async (input: HTMLElement, value: string) => {
    await act(async () => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const fileOf = (name: string, bytes: Uint8Array) => new File([bytes as BlobPart], name);

afterEach(async () => {
    await act(async () => root?.unmount());
    root = undefined;
    saved.length = 0;
    document.body.innerHTML = "";
});

describe("a host's files in the Files page", () => {
    // FAULTS: the plugin sent to a host the dock has not allowed; the person asked by Home without a press of
    // theirs (`ask: true` on opening the view); a "no" at Home taken as a yes.
    it("nothing is asked of a host until Home says Files may reach it, and Home asks the person only on their press", async () => {
        const plugin = new Played();
        const dock = new Dock(new Set(), false);
        await view(plugin, dock);
        expect(text(at("host-not-allowed"))).toMatch(/Files has not been allowed to reach files\.example yet/);
        expect([dock.asked, plugin.made()]).toEqual([[{ domain: "files.example", ask: false }], []]);
        // The person presses, and says no at Home: still nothing.
        await press(at("host-allow"));
        expect([dock.asked.at(-1), plugin.made(), !!at("host-not-allowed")]).toEqual([{ domain: "files.example", ask: true }, [], true]);
        // They press again and say yes: the list is read.
        dock.answer = true;
        await press(at("host-allow"));
        expect(plugin.made()).toEqual(["files"]);
        expect(plugin.last("files")).toEqual({ domain: "files.example" });
        expect(all("host-file").map((row) => row.dataset.path)).toEqual(["docs/plan.md", "films/launch.mp4", "photos/harbour.jpg", "taxes.pdf"]);
    });

    // FAULT: outside Home the view shown empty, or the plugin tried anyway.
    it("outside Home it says where a host is reached from, and asks the plugin nothing", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(), true, { reason: "no-dock", message: "open this app in Home" }));
        expect(text(at("host-fault"))).toMatch(/reached through Home\. Open Files in Home/);
        expect(plugin.made()).toEqual([]);
    });

    // FAULTS: an unsealed file shown as sealed (or the reverse); a public file without the word that the person
    // pays; a file's readers not named; the two separate things (who is handed it, whether it is sealed) merged.
    it("each file says whether it is sealed and, apart from that, who the host hands it to", async () => {
        await view(new Played(), new Dock(new Set(["files.example"])));
        const says = (path: string) => [text(at("host-file-sealed", fileRow(path))), text(at("host-file-who", fileRow(path)))];
        expect(says("docs/plan.md")).toEqual(["Sealed: only you can open it", "Anyone signed in"]);
        expect(says("films/launch.mp4")).toEqual(["Not sealed: the host's operator could read it", "Publicyou pay for reads by people who are not signed in"]);
        expect(says("photos/harbour.jpg")).toEqual(["Not sealed: the host's operator could read it", "@bob, @carol"]);
        expect(says("taxes.pdf")).toEqual(["Sealed: only you can open it", "Only you"]);
        expect(text(at("host-kept"))).toBe("30 bytes kept here.");
        expect(all("host-folder").map((row) => row.dataset.path)).toEqual(["docs", "films", "photos"]);
    });

    // FAULTS: a file drawn under a folder it is not in (a folder's own file listed after the files of a folder
    // inside it, at the same depth); a file's name shown as another's.
    it("the list is in a file manager's order: in each folder its folders first, then its own files, each under its folder", async () => {
        const plugin = new Played();
        plugin.files.push(kept("docs/drafts/letter.txt", bytesOf(2, 8), true), kept("docs/a.md", bytesOf(2, 9), true));
        await view(plugin, new Dock(new Set(["files.example"])));
        const drawn = all("host-list")[0].querySelectorAll<HTMLElement>('[data-testid="host-folder"], [data-testid="host-file"]');
        expect(Array.from(drawn, (row) => `${row.dataset.testid === "host-folder" ? "+" : " "}${row.style.paddingLeft} ${row.dataset.testid === "host-folder" ? row.dataset.path : text(at("host-file-name", row))}`)).toEqual([
            "+0.5rem docs",
            "+1.75rem docs/drafts",
            " 3rem letter.txt",
            " 1.75rem a.md",
            " 1.75rem plan.md",
            "+0.5rem films",
            " 1.75rem launch.mp4",
            "+0.5rem photos",
            " 1.75rem harbour.jpg",
            " 0.5rem taxes.pdf",
        ]);
    });

    // FAULTS: "Delete" that removes with no question, or on "Cancel"; the question naming another file; the row
    // left in the list after the file is gone.
    it("Delete asks first, naming the file: Cancel removes nothing, the second button removes that file", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        await press(at("host-delete", fileRow("taxes.pdf")));
        expect(text(at("confirm-sheet"))).toMatch(/^Delete taxes\.pdf\?/);
        expect(plugin.made("files")).toEqual([]);
        await press(at("confirm-no"));
        expect([plugin.made("files"), !!fileRow("taxes.pdf"), all("host-note").length]).toEqual([[], true, 0]);
        await press(at("host-delete", fileRow("taxes.pdf")));
        await press(at("confirm-yes"));
        expect(plugin.last("remove")).toEqual({ domain: "files.example", path: "taxes.pdf" });
        expect(all("host-file").map((row) => row.dataset.path)).toEqual(["docs/plan.md", "films/launch.mp4", "photos/harbour.jpg"]);
    });

    // FAULTS: a replacement stored under the new file's own name; an unsealed file replaced by a sealed one (or
    // the reverse) because of the upload box; the old file replaced with no question; other bytes stored.
    it("Replace asks first, then stores the chosen file's bytes at the same name, sealed or not as the file there was", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        expect((at("host-seal") as HTMLInputElement).checked).toBe(true);
        const newer = bytesOf(11, 9);
        await press(at("host-replace", fileRow("films/launch.mp4")));
        await choose(at("host-replace-input"), [fileOf("other-name.mov", newer)]);
        expect(text(at("confirm-sheet"))).toMatch(/^Replace films\/launch\.mp4\?.*\(9 bytes\) is replaced by the one you chose \(11 bytes\)/);
        expect(plugin.made("files")).toEqual([]);
        await press(at("confirm-yes"));
        expect(plugin.last("put_begin")).toEqual({ domain: "files.example", path: "films/launch.mp4", size: 11, sealed: false });
        expect(plugin.made("files")).toEqual(["put_begin", "put_part", "put_part", "put_part", "put_end"]);
        expect([...plugin.files.find((file) => file.path === "films/launch.mp4")!.bytes]).toEqual([...newer]);
        expect(plugin.files.some((file) => file.path === "other-name.mov")).toBe(false);
    });

    // FAULTS: an upload stored unsealed while the box says sealed (the host's operator could then read what the
    // person was told only they can open), or sealed when they unticked it; a new file asking a question.
    it("a new file is sealed unless the person unticks the box, and is stored with no question", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        await choose(at("host-files-input"), [fileOf("one.txt", bytesOf(3, 5))]);
        expect([at("confirm-sheet"), plugin.last("put_begin")]).toEqual([undefined, { domain: "files.example", path: "one.txt", size: 3, sealed: true }]);
        expect(text(at("host-file-sealed", fileRow("one.txt")))).toBe("Sealed: only you can open it");
        await press(at("host-seal"));
        await choose(at("host-files-input"), [fileOf("two.txt", bytesOf(3, 6))]);
        expect(plugin.last("put_begin")).toEqual({ domain: "files.example", path: "two.txt", size: 3, sealed: false });
        expect(text(at("host-file-sealed", fileRow("two.txt")))).toBe("Not sealed: the host's operator could read it");
    });

    // FAULT: why the host refused swallowed; the page saying a file is there that is not.
    it("a file the host refuses is not in the list, and why is said", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        plugin.failing.put_begin = "this file is larger than a host can take unsealed";
        await choose(at("host-files-input"), [fileOf("big.bin", bytesOf(3, 5))]);
        expect(text(at("host-note"))).toBe("big.bin: This file is larger than a host can take unsealed.");
        expect(all("host-file").some((row) => row.dataset.path === "big.bin")).toBe(false);
    });

    // FAULTS: public set with no question, or on "Cancel"; named readers sent with "@" or lost; the level of
    // another file changed; a level other than public held up by a question.
    it("Share sets who is handed the file: named people at once, public only after the page's question", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        await press(at("host-share", fileRow("taxes.pdf")));
        expect(text(at("share-sheet"))).toMatch(/^Who can read taxes\.pdf\?/);
        await press(at("share-level-3"));
        expect((at("share-save") as HTMLButtonElement).disabled).toBe(true);
        // (Nobody's sign-in to a browser: an example, words that are not a manager's, no name.)
        const readers = at("share-readers") as HTMLInputElement;
        expect([readers.placeholder, readers.getAttribute("aria-label"), readers.hasAttribute("name"), readers.getAttribute("autocomplete"), readers.getAttribute("data-form-type")]).toEqual(["bob carol", "Who may read, separated by spaces", false, "off", "other"]);
        await typed(at("share-readers"), "@Bob, carol bob");
        expect(text(at("share-sealed"))).toBe("This file is sealed. The people you share with are handed it but cannot open it yet.");
        await press(at("share-save"));
        expect([plugin.last("share"), at("confirm-sheet")]).toEqual([{ domain: "files.example", path: "taxes.pdf", read: 3, readers: ["bob", "carol"] }, undefined]);
        expect(text(at("host-file-who", fileRow("taxes.pdf")))).toBe("@bob, @carol");
        // Public: asked first.
        const before = plugin.made().filter((method) => method === "share").length;
        await press(at("host-share", fileRow("taxes.pdf")));
        await press(at("share-level-1"));
        await press(at("share-save"));
        expect(text(at("confirm-sheet"))).toMatch(/^Make taxes\.pdf public\?.*You pay @hosta for the reads by people who are not signed in/);
        await press(at("confirm-no"));
        expect([plugin.made().filter((method) => method === "share").length, text(at("host-file-who", fileRow("taxes.pdf")))]).toEqual([before, "@bob, @carol"]);
        await press(at("host-share", fileRow("taxes.pdf")));
        await press(at("share-level-1"));
        await press(at("share-save"));
        await press(at("confirm-yes"));
        expect(plugin.last("share")).toEqual({ domain: "files.example", path: "taxes.pdf", read: 1, readers: [] });
        expect(text(at("host-file-who", fileRow("docs/plan.md")))).toBe("Anyone signed in");
    });

    // FAULT: a folder shared as one file, or the folder's files not counted in what the person is told.
    it("a folder is shared whole, and the sheet says how many files that is", async () => {
        const plugin = new Played();
        plugin.files.push(kept("docs/notes.txt", bytesOf(2, 8), false));
        await view(plugin, new Dock(new Set(["files.example"])));
        await press(at("host-share", all("host-folder").find((row) => row.dataset.path === "docs")));
        expect(text(at("share-sheet"))).toMatch(/^Who can read the folder docs\?All 2 files in it now, and every file you put into it later\./);
        await press(at("share-level-2"));
        await press(at("share-save"));
        expect(plugin.last("share")).toEqual({ domain: "files.example", path: "docs", read: 2, readers: [] });
    });

    // FAULTS: parts read out of order or one left out; another file's bytes handed over; the folder in the name.
    it("Download hands over the file's own bytes, every part in order", async () => {
        const plugin = new Played();
        await view(plugin, new Dock(new Set(["files.example"])));
        await press(at("host-download", fileRow("docs/plan.md")));
        expect(plugin.calls.filter((call) => call.method === "get_part").map((call) => call.args)).toEqual(
            [0, 1, 2].map((index) => ({ domain: "files.example", path: "docs/plan.md", index })),
        );
        expect(saved).toEqual([{ name: "plan.md", bytes: [...bytesOf(10, 1)] }]);
    });
});

describe("the Files page with the account's hosts", () => {
    const page = async (plugin: FakePlugin, hosts?: { plugin: Played; reach: Reach }) => {
        window.history.replaceState(null, "", "/");
        await mount(<App plugin={plugin} hosts={hosts} />);
    };
    const mine = () => new FakePlugin("alice").file("alice", "/notes.txt", 2000);

    // FAULTS: the hosts in another order than the account's; the network's own toolbar (New folder, Upload) left
    // over a host's files, where a press on it would store on the network; no way back to the network's files.
    it("lists the account's hosts in its order; a press shows that host's files in place of the network's, and back", async () => {
        const plugin = new Played();
        await page(mine(), { plugin, reach: new Dock(new Set(["files.example"])) });
        expect(all("host-place").map((place) => place.dataset.domain)).toEqual(["files.example", "keep.harbour.example"]);
        expect([!!at("host-view"), !!at("file-list"), plugin.made()]).toEqual([false, true, ["mine"]]);
        await press(at("host-place"));
        expect([at("host-view")?.dataset.domain, !!at("file-list"), at("new-folder").closest(".hidden") !== null]).toEqual(["files.example", false, true]);
        expect(all("host-file").length).toBe(4);
        await press(at("tree-folder"));
        expect([!!at("host-view"), !!at("file-list"), at("new-folder").closest(".hidden") !== null]).toEqual([false, true, false]);
    });

    // FAULT: the registry asked, or a host offered, for nobody (signed out) or in somebody else's files.
    it("nobody signed in, and somebody else's files: no host is listed and nothing is asked", async () => {
        const plugin = new Played();
        await page(new FakePlugin(""), { plugin, reach: new Dock(new Set()) });
        expect([all("host-place").length, plugin.made()]).toEqual([0, []]);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const other = new Played();
        window.history.replaceState(null, "", "/@bob/");
        const files = mine().file("bob", "/site/index.html", 10);
        await mount(<App plugin={files} hosts={{ plugin: other, reach: new Dock(new Set()) }} />);
        expect([document.body.textContent?.includes("bob's files"), all("host-place").length, all("host-strip").length]).toEqual([true, 0, 0]);
    });
});
