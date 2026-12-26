// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API: what a press, a name
// typed in place and a drop become as calls of the client plugin, and that
// the list is drawn again when the plugin says the folder changed.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ROW } from "@/lib/drop";
import { FakePlugin, fileOf } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => {} }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
let host: HTMLElement;

const settle = async () => {
    for (let i = 0; i < 40; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, address: string) => {
    window.history.replaceState(null, "", address);
    host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root.render(<App plugin={plugin} />));
    await settle();
};
const text = () => (document.body.textContent ?? "").replace(/\s+/g, " ");
const row = (name: string) => document.querySelector<HTMLElement>(`[data-testid="file-row"][data-name="${name}"]`)!;
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="file-row"]'), (el) => el.dataset.name);
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const button = (label: string) => Array.from(document.querySelectorAll("button")).find((b) => b.textContent?.trim() === label);

/** What is dragged: a row of the list, or files from outside the page. */
const dragged = (data: { row?: string; files?: File[] }) => ({
    types: data.row ? [ROW] : ["Files"],
    getData: (type: string) => (type === ROW ? (data.row ?? "") : ""),
    setData: () => {},
    files: data.files ?? [],
    items: (data.files ?? []).map((file) => ({ kind: "file", getAsFile: () => file, webkitGetAsEntry: () => null })),
});
const fire = async (el: Element, type: string, data: ReturnType<typeof dragged>) => {
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(event, "dataTransfer", { value: data });
    await act(async () => { el.dispatchEvent(event); });
    await settle();
};
const type = async (input: HTMLInputElement, value: string) => {
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!;
        set.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => {
        input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    });
    await settle();
};

const alice = () =>
    new FakePlugin("alice")
        .folder("alice", "/photos")
        .file("alice", "/notes.txt", 2000)
        .file("alice", "/site/index.html", 4198)
        .file("alice", "/site/css/main.css", 300)
        .file("bob", "/site/index.html", 2048)
        .folder("bob", "/site/img");

beforeEach(() => { document.body.innerHTML = ""; });
afterEach(async () => { await act(async () => root?.unmount()); });

describe("your own files", () => {
    it("opens the folder of the address and lists it", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/site/");
        // The folders above it once, for the tree; then the folder itself.
        expect(plugin.made("open_folder")).toEqual([
            { account: "alice", path: "/" },
            { account: "alice", path: "/site" },
        ]);
        expect(rows()).toEqual(["css", "index.html"]);
        expect(text()).toContain("This folder keeps the files of your website.");
        expect(document.querySelector<HTMLAnchorElement>('[data-testid="open-site"]')!.href).toContain("//alice.");
        expect(text()).toContain("New folder");
        expect(text()).toContain("Upload files");
        expect(text()).toContain('Drop files or folders here to add them to "site"');
    });

    it("goes from / to your own files when signed in", async () => {
        const plugin = alice();
        await show(plugin, "/");
        expect(window.location.pathname).toBe("/@alice/");
        expect(rows()).toEqual(["notes.txt", "photos", "site"]);
    });

    it("makes a folder by the name typed in place", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await press(document.querySelector('[data-testid="new-folder"]'));
        await type(document.querySelector<HTMLInputElement>('[data-testid="name-field"]')!, "drafts");
        expect(plugin.made("make_folder")).toEqual([{ path: "/drafts" }]);
        // Listed again on the plugin's event.
        expect(rows()).toEqual(["drafts", "notes.txt", "photos", "site"]);
    });

    it("says next to the name why it cannot be given, and asks nothing of the plugin", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await press(document.querySelector('[data-testid="new-folder"]'));
        await type(document.querySelector<HTMLInputElement>('[data-testid="name-field"]')!, "photos");
        expect(plugin.made("make_folder")).toEqual([]);
        expect(document.querySelector('[data-testid="new-folder-row"]')!.textContent).toContain('There is already a "photos" here.');
    });

    it("moves a row dragged onto a folder", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await fire(row("photos"), "drop", dragged({ row: "/notes.txt" }));
        expect(plugin.made("move_to")).toEqual([{ from: "/notes.txt", to: "/photos/notes.txt" }]);
        expect(rows()).toEqual(["photos", "site"]);
    });

    it("moves a row dragged onto a folder of the tree", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/site/");
        const top = document.querySelector('[data-testid="tree-folder"][data-path="/"]')!;
        await fire(top, "drop", dragged({ row: "/site/index.html" }));
        expect(plugin.made("move_to")).toEqual([{ from: "/site/index.html", to: "/index.html" }]);
    });

    it("says under the row why a move failed", async () => {
        const plugin = alice();
        plugin.failing.set("move_to", "there is already a notes.txt in that folder");
        await show(plugin, "/@alice/");
        await fire(row("photos"), "drop", dragged({ row: "/notes.txt" }));
        expect(row("notes.txt").textContent).toContain("There is already a notes.txt in that folder.");
    });

    it("asks before an upload, then sends files dropped on the list", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/site/");
        const files = [fileOf("index.html", 5000, 3), fileOf("logo.png", 18432, 4)];
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", dragged({ files }));
        // Dialog 2: read once, the estimate asked, nothing sent yet.
        const dialog = document.querySelector('[data-testid="upload-dialog"]')!;
        expect(dialog.textContent).toContain('Add 2 files to "site"');
        expect(dialog.textContent).toContain("replaces the one there");
        expect(dialog.textContent).toContain("New storage:");
        expect(plugin.made("upload_begin")).toEqual([
            { path: "/site/index.html", size: 5000, tier: 1, name: "index.html" },
            { path: "/site/logo.png", size: 18432, tier: 1, name: "logo.png" },
        ]);
        expect(plugin.made("estimate_upload")).toHaveLength(1);
        expect(plugin.made("upload_next")).toEqual([]);

        await press(document.querySelector('[data-testid="confirm-upload"]'));
        expect(plugin.made("upload_send")).toHaveLength(2);
        expect(rows()).toEqual(["css", "index.html", "logo.png"]);
        expect(document.querySelector('[data-testid="uploads-strip"]')!.textContent).toContain("Uploaded 2 files");
    });

    it("sends files dropped on a folder into that folder", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await fire(row("photos"), "drop", dragged({ files: [fileOf("cat.png", 100)] }));
        expect(document.querySelector('[data-testid="upload-dialog"]')!.textContent).toContain('Add 1 file to "photos"');
        expect(plugin.made("upload_begin")).toEqual([{ path: "/photos/cat.png", size: 100, tier: 1, name: "cat.png" }]);
    });

    it("cancels what was read when the dialog is given up", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", dragged({ files: [fileOf("a.txt", 10)] }));
        await press(button("Cancel"));
        expect(plugin.made("upload_cancel")).toEqual([{ id: "upload-1" }]);
        expect(plugin.made("upload_next")).toEqual([]);
        expect(document.querySelector('[data-testid="uploads-strip"]')).toBeNull();
    });

    it("reads the files again when they are to be kept for contracts", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", dragged({ files: [fileOf("code.wasm", 10)] }));
        const radios = document.querySelectorAll<HTMLInputElement>('[data-testid="upload-dialog"] input[name="tier"]');
        await press(radios[1]);
        expect(plugin.made("upload_cancel")).toEqual([{ id: "upload-1" }]);
        expect(plugin.made("upload_begin").map((args) => args.tier)).toEqual([1, 0]);
        expect(plugin.made("estimate_upload")).toHaveLength(2);
    });

    it("shows a failed upload in the strip, and continues it", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", dragged({ files: [fileOf("a.bin", 3 << 20)] }));
        plugin.failing.set("upload_send", "the connection was lost");
        await press(document.querySelector('[data-testid="confirm-upload"]'));
        const strip = () => document.querySelector('[data-testid="uploads-strip"]')!.textContent!;
        expect(strip()).toContain("Could not finish: The connection was lost.");
        expect(rows()).not.toContain("a.bin");
        await press(button("Continue"));
        expect(rows()).toContain("a.bin");
        expect(strip()).toContain("Uploaded 1 file");
    });

    it("makes a dropped folder one publish, in place of `site` when dropped on it", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/site/");
        const index = fileOf("index.html", 700, 5);
        const css = fileOf("main.css", 90, 6);
        const entry = (file: File) => ({ isFile: true, isDirectory: false, name: file.name, file: (ok: (f: File) => void) => ok(file) });
        const folder = {
            isFile: false, isDirectory: true, name: "mysite",
            createReader: () => {
                let given = false;
                return { readEntries: (ok: (list: unknown[]) => void) => { ok(given ? [] : [entry(index), entry(css)]); given = true; } };
            },
        };
        const data = { ...dragged({ files: [] }), items: [{ kind: "file", getAsFile: () => null, webkitGetAsEntry: () => folder }] };
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", data as never);
        const dialog = document.querySelector('[data-testid="upload-dialog"]')!;
        expect(dialog.textContent).toContain('Add the folder "mysite" to "site"');
        expect(dialog.textContent).toContain('in place of everything in "site"');
        expect(plugin.made("upload_begin").map((args) => args.path)).toEqual(["", ""]);
        await press(document.querySelector('[data-testid="confirm-upload"]'));
        expect(plugin.made("publish")).toHaveLength(1);
        expect(plugin.made("publish")[0].path).toBe("/site");
        expect((plugin.made("publish")[0].files as { path: string }[]).map((file) => file.path)).toEqual(["index.html", "main.css"]);
        expect(rows()).toEqual(["index.html", "main.css"]);
    });

    it("asks before an unpin, then unpins", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        // Delete on a focused row is the menu's Unpin.
        await act(async () => { row("notes.txt").dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true })); });
        await settle();
        const dialog = document.querySelector('[data-testid="unpin-dialog"]')!;
        expect(dialog.textContent).toContain('Unpin "notes.txt"?');
        expect(dialog.textContent).toContain("Storage released:");
        expect(plugin.made("estimate_unpin")).toEqual([{ path: "/notes.txt" }]);
        expect(plugin.made("unpin")).toEqual([]);
        await press(document.querySelector('[data-testid="confirm-unpin"]'));
        expect(plugin.made("unpin")).toEqual([{ path: "/notes.txt" }]);
        expect(rows()).toEqual(["photos", "site"]);
    });

    it("keeps the file when Keep is pressed", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await act(async () => { row("notes.txt").dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true })); });
        await settle();
        await press(button("Keep"));
        expect(plugin.made("unpin")).toEqual([]);
        expect(rows()).toContain("notes.txt");
    });

    it("renames in place with F2", async () => {
        const plugin = alice();
        await show(plugin, "/@alice/");
        await act(async () => { row("notes.txt").dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true })); });
        await settle();
        await type(document.querySelector<HTMLInputElement>('[data-testid="name-field"]')!, "todo.txt");
        expect(plugin.made("move_to")).toEqual([{ from: "/notes.txt", to: "/todo.txt" }]);
        expect(rows()).toEqual(["photos", "site", "todo.txt"]);
    });
});

describe("a name that begins with # or has one in it", () => {
    // "#" begins a URL's fragment. The page's own address has a FOLDER's names in it (a file has no address of the
    // page: it is downloaded through the plugin), so a folder named with one is the case that could be cut.
    const hashed = () =>
        new FakePlugin("alice")
            .file("alice", "/to/#lahl5g6q6hxia", 12)
            .file("alice", "/to/a#b", 7)
            .file("alice", "/to/#box/inner.txt", 3);

    it("is listed, opened as a folder at an address that is not cut, and read again from that address", async () => {
        const plugin = hashed();
        await show(plugin, "/@alice/to/");
        expect([...rows()].sort()).toEqual(["#box", "#lahl5g6q6hxia", "a#b"]);
        // Enter on the folder's row opens it: the name is in the address as %23, and nothing is after a "#".
        await act(async () => { row("#box").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
        await settle();
        expect([window.location.pathname, window.location.hash]).toEqual(["/@alice/to/%23box/", ""]);
        expect(plugin.made("open_folder").pop()).toEqual({ account: "alice", path: "/to/#box" });
        expect(rows()).toEqual(["inner.txt"]);
        // The address, loaded again (a reload, a link followed), is the same folder.
        const address = window.location.pathname;
        await act(async () => root.unmount());
        const again = hashed();
        await show(again, address);
        expect(again.made("open_folder").pop()).toEqual({ account: "alice", path: "/to/#box" });
        expect(rows()).toEqual(["inner.txt"]);
    });

    it("is renamed to, renamed from and unpinned by its name as it is", async () => {
        const plugin = hashed();
        await show(plugin, "/@alice/to/");
        await act(async () => { row("#lahl5g6q6hxia").dispatchEvent(new KeyboardEvent("keydown", { key: "F2", bubbles: true })); });
        await settle();
        await type(document.querySelector<HTMLInputElement>('[data-testid="name-field"]')!, "#mbcd5g6q6hxia");
        expect(plugin.made("move_to")).toEqual([{ from: "/to/#lahl5g6q6hxia", to: "/to/#mbcd5g6q6hxia" }]);
        expect(rows()).toContain("#mbcd5g6q6hxia");
        await act(async () => { row("a#b").dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true })); });
        await settle();
        expect(document.querySelector('[data-testid="unpin-dialog"]')!.textContent).toContain('Unpin "a#b"?');
        await press(document.querySelector('[data-testid="confirm-unpin"]'));
        expect(plugin.made("unpin")).toEqual([{ path: "/to/a#b" }]);
        expect([...rows()].sort()).toEqual(["#box", "#mbcd5g6q6hxia"]);
    });
});

describe("the apps that keep files for you", () => {
    const at = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
    it("are listed with your own files, and stopped from there", async () => {
        const plugin = alice().app("shop", { quota: 65536, used: 12288 }).app("home", { quota: 16384, by_default: true });
        await show(plugin, "/@alice/");
        expect(at("apps-section")).toBeTruthy();
        expect(at("app-row-shop")?.textContent).toContain("12.0 KB of 64.0 KB used");
        expect(at("app-row-home")?.textContent).toContain("Given by the network for its settings");
        await press(at("app-stop-shop"));
        expect(plugin.made("app_end")).toEqual([{ app: "shop", delete: false }]);
        expect(at("app-allow-shop")).toBeTruthy();
    });
    it("are one short line when there are none", async () => {
        await show(alice(), "/@alice/");
        expect(at("apps-section")?.textContent).toContain("No app keeps files for you.");
    });
    it("are not shown with somebody else's files, nor to nobody", async () => {
        const plugin = alice().app("shop");
        await show(plugin, "/@bob/");
        expect(at("apps-section")).toBeNull();
        expect(plugin.made("app_folders")).toEqual([]);
        await act(async () => root.unmount());
        const nobody = new FakePlugin("").app("shop");
        nobody.folder("bob", "/");
        await show(nobody, "/@bob/");
        expect(at("apps-section")).toBeNull();
        expect(nobody.made("app_folders")).toEqual([]);
    });
});

describe("somebody else's files", () => {
    it("is the same page with everything that changes files left out", async () => {
        const plugin = alice();
        await show(plugin, "/@bob/site/");
        expect(rows()).toEqual(["img", "index.html"]);
        expect(text()).toContain("bob's files");
        expect(text()).toContain("This folder keeps the files of bob's website.");
        expect(document.querySelector('[data-testid="new-folder"]')).toBeNull();
        expect(document.querySelector('[data-testid="upload-files"]')).toBeNull();
        expect(text()).not.toContain("Drop files or folders here");
        expect(document.querySelector('[data-testid="uploads-strip"]')).toBeNull();
        // A drop does nothing there.
        await fire(document.querySelector('[data-testid="drop-target"]')!, "drop", dragged({ files: [fileOf("x.txt", 5)] }));
        await fire(row("img"), "drop", dragged({ row: "/site/index.html" }));
        expect(plugin.made("upload_begin")).toEqual([]);
        expect(plugin.made("move_to")).toEqual([]);
    });

    it("says an account has no such folder, and leads to its files", async () => {
        const plugin = alice();
        await show(plugin, "/@bob/drafts/");
        expect(text()).toContain('bob has nothing named "drafts" here.');
        await press(button("Go to bob's files"));
        expect(window.location.pathname).toBe("/@bob/");
        expect(rows()).toEqual(["site"]);
    });
});

describe("nobody signed in", () => {
    it("shows the way to sign in, and an account's files read-only", async () => {
        const plugin = alice();
        plugin.user = "";
        await show(plugin, "/");
        expect(text()).toContain("Keep files and a website on the network.");
        expect(document.querySelector('[data-testid="sign-in"]')).toBeTruthy();
        expect(plugin.made("open_folder")).toEqual([]);
        await act(async () => root.unmount());
        document.body.innerHTML = "";
        await show(plugin, "/@bob/site/");
        expect(rows()).toEqual(["img", "index.html"]);
        expect(document.querySelector('[data-testid="header-sign-in"]')).toBeTruthy();
        expect(document.querySelector('[data-testid="upload-files"]')).toBeNull();
    });
});

describe("an account whose name is hashed (gofractally/psibase#2718)", () => {
    // `tkbznonku` is a name that does not fit an account's number: the number's own text is "#lahl5g6q6hxia", which
    // is what the plugin answers as the account opened, whichever of the two it was asked by. The page writes the
    // account it was answered into its addresses. THE FAULT THIS CATCHES: written as it is, `/@#lahl5g6q6hxia/docs/`
    // is the path `/@` and a fragment, and read again it is NO account: the page opens the signed-in user's own files.
    const theirs = () =>
        new FakePlugin("alice")
            .file("alice", "/mine.txt", 1)
            .file("#lahl5g6q6hxia", "/docs/deep/a.txt", 5)
            .file("#lahl5g6q6hxia", "/docs/b.txt", 5);
    const tree = () =>
        Array.from(document.querySelectorAll<HTMLElement>('[data-testid="tree-folder"]'), (el) => el.dataset.path);

    for (const written of ["tkbznonku", "%23lahl5g6q6hxia"])
        it(`is opened at /@${written}/, and a folder of its files has an address that reads back to it`, async () => {
            const plugin = theirs();
            await show(plugin, `/@${written}/`);
            expect(plugin.made("open_folder").pop()).toEqual({ account: decodeURIComponent(written), path: "/" });
            expect(rows()).toEqual(["docs"]);
            await act(async () => { row("docs").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
            await settle();
            expect([...rows()].sort()).toEqual(["b.txt", "deep"]);
            // The account is in the address escaped: nothing is after a "#".
            expect([window.location.pathname, window.location.hash]).toEqual(["/@%23lahl5g6q6hxia/docs/", ""]);
            // The address, loaded again (a reload, a link followed), is the same account's folder.
            const address = window.location.pathname;
            await act(async () => root.unmount());
            const again = theirs();
            await show(again, address);
            expect(again.made("open_folder").pop()).toEqual({ account: "#lahl5g6q6hxia", path: "/docs" });
            expect([...rows()].sort()).toEqual(["b.txt", "deep"]);
            expect(text()).not.toContain("mine.txt");
        });

    it("keeps the folders above in the tree when it is opened by its name, deep (the account is one, by number)", async () => {
        await show(theirs(), "/@tkbznonku/docs/deep/");
        expect(rows()).toEqual(["a.txt"]);
        expect(tree()).toEqual(["/", "/docs", "/docs/deep"]);
    });
});
