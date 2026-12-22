import { describe, expect, it } from "vitest";

import { FakePlugin, fileOf } from "@/test/fake-plugin";

import { type DroppedEntry, pickedOfEntries, pickedOfFiles } from "./drop";
import {
    type Begun,
    canReplace,
    cancel,
    download,
    estimate,
    inPlaceOf,
    moveInto,
    planOf,
    prepare,
    publish,
    rename,
    send,
} from "./files";
import { fromHex, toHex } from "@psibase/host-stores";
import { TIER } from "./plugin";

/** A dropped folder, as the browser gives it. */
const dir = (name: string, inner: DroppedEntry[]): DroppedEntry => ({
    isFile: false,
    isDirectory: true,
    name,
    createReader: () => {
        let given = false;
        return {
            readEntries: (ok) => {
                ok(given ? [] : inner);
                given = true;
            },
        };
    },
});
const leaf = (file: File): DroppedEntry => ({
    isFile: true,
    isDirectory: false,
    name: file.name,
    file: (ok) => ok(file),
});

describe("bytes as hex text", () => {
    it("goes there and back", () => {
        const bytes = new Uint8Array([0, 1, 15, 16, 127, 128, 255]);
        expect(toHex(bytes)).toBe("00010f107f80ff");
        expect(Array.from(fromHex("00010f107f80ff"))).toEqual(Array.from(bytes));
        expect(fromHex(toHex(new Uint8Array(20000).fill(171))).every((b) => b === 171)).toBe(true);
    });
});

describe("what was picked or dropped becomes a plan", () => {
    it("puts each file at its name in the folder", () => {
        const plan = planOf(pickedOfFiles([fileOf("a.txt", 3), fileOf("b.txt", 4)]), "/site");
        expect(plan.trees).toEqual([]);
        expect(plan.files.map((file) => file.path)).toEqual(["/site/a.txt", "/site/b.txt"]);
    });
    it("reads a dropped folder through, and makes it ONE tree", async () => {
        const picked = await pickedOfEntries([
            dir("mysite", [leaf(fileOf("index.html", 10)), dir("css", [leaf(fileOf("a.css", 5))])]),
            leaf(fileOf("loose.txt", 2)),
        ]);
        expect(picked.map((one) => one.name)).toEqual(["mysite/index.html", "mysite/css/a.css", "loose.txt"]);
        const plan = planOf(picked, "/");
        expect(plan.files.map((file) => file.path)).toEqual(["/loose.txt"]);
        expect(plan.trees).toHaveLength(1);
        expect(plan.trees[0].path).toBe("/mysite");
        expect(plan.trees[0].files.map((file) => file.path)).toEqual(["index.html", "css/a.css"]);
        expect(canReplace(plan)).toBe(false);
    });
    it("can put one dropped folder in place of the folder it was dropped on", () => {
        const plan = planOf([{ file: fileOf("index.html", 1), name: "mysite/index.html" }], "/site");
        expect(canReplace(plan)).toBe(true);
        expect(plan.trees[0].path).toBe("/site/mysite");
        expect(inPlaceOf(plan, "/site").trees[0].path).toBe("/site");
    });
});

describe("an upload, step by step", () => {
    it("begins, gives the bytes to be hashed, asks the cost, then sends what is asked for", async () => {
        const plugin = new FakePlugin().folder("alice", "/site");
        const file = fileOf("intro.mp4", (5 << 20) + 17);
        const begun = await prepare(plugin, planOf([{ file, name: file.name }], "/site"), TIER.pages);
        expect(plugin.made("upload_begin")).toEqual([{ path: "/site/intro.mp4", size: file.size, tier: 1, name: "intro.mp4" }]);
        // In pieces of at most 4 MiB, from the start, all of it.
        const hashed = plugin.made("upload_hash").map((args) => (args.bytes as string).length / 2);
        expect(hashed.every((n) => n <= 4 << 20)).toBe(true);
        expect(hashed.reduce((a, b) => a + b, 0)).toBe(file.size);
        expect(begun[0].handle).not.toBe("");

        const cost = await estimate(plugin, begun.map((one) => one.id));
        expect(plugin.made("estimate_upload")).toEqual([{ uploads: [begun[0].id] }]);
        expect(cost.bytes).toBe(file.size + 40);

        expect(await send(plugin, begun[0].id, file)).toBe(true);
        // Exactly the bytes `upload_next` asked for, at the offset it said.
        expect(plugin.made("upload_send").map((args) => [args.offset, (args.bytes as string).length / 2])).toEqual([
            [0, 2 << 20],
            [2 << 20, 2 << 20],
            [4 << 20, (1 << 20) + 17],
        ]);
        expect(plugin.names("alice", "/site")).toEqual(["intro.mp4"]);
    });

    it("a file stored compressed is sent by the plugin from what it holds, and its download is the file", async () => {
        const plugin = new FakePlugin().folder("alice", "/site");
        plugin.compresses = /\.js$/;
        const file = fileOf("app.js", (3 << 20) + 5);
        const begun = await prepare(plugin, planOf([{ file, name: file.name }], "/site"), TIER.pages);
        // Known once it is hashed: it is stored compressed, as fewer bytes.
        expect([begun[0].encoding, begun[0].stored]).toEqual(["br", Math.ceil(file.size / 2)]);
        expect(await send(plugin, begun[0].id, file)).toBe(true);
        // The plugin asked for parts of what IT holds: the page gave no bytes, at the offsets asked.
        expect(plugin.made("upload_send").map((args) => [args.offset, args.bytes])).toEqual([[0, ""]]);
        expect(plugin.names("alice", "/site")).toEqual(["app.js"]);
        plugin.calls = [];
        await plugin.call("open_folder", { account: "alice", path: "/site" });
        const listed = (await plugin.call("entries", { page: { first: 10, after: null, last: null, before: null } })).edges[0].node;
        expect(listed.encoding).toBe("br");
        // A dropped folder: `publish` is told which of its files are stored compressed.
        const tree = planOf(
            await pickedOfEntries([dir("v2", [leaf(fileOf("app.js", 100, 3)), leaf(fileOf("logo.png", 60, 4))])]),
            "/",
        );
        const files = await prepare(plugin, tree, TIER.pages);
        for (const one of files) await send(plugin, one.id, one.file);
        await publish(plugin, tree.trees[0], files);
        expect(plugin.made("upload_begin").map((args) => [args.path, args.name])).toEqual([
            ["", "app.js"],
            ["", "logo.png"],
        ]);
        expect(plugin.made("publish")[0].files).toEqual([
            { path: "app.js", handle: files[0].handle, encoding: "br" },
            { path: "logo.png", handle: files[1].handle, encoding: "" },
        ]);
        // A download's progress is by parts where what comes is the file's own bytes.
        const seen: [number, number][] = [];
        const got = await download(plugin, "alice", "/site/app.js", (have, of) => seen.push([have, of]));
        expect(got?.parts.reduce((sum, part) => sum + part.length, 0)).toBe(file.size);
        expect(seen[seen.length - 1]).toEqual([4, 4]);
    });

    it("hashes an empty file with one empty piece", async () => {
        const plugin = new FakePlugin().folder("alice", "/");
        const begun = await prepare(plugin, planOf([{ file: fileOf("empty.txt", 0), name: "empty.txt" }], "/"), TIER.pages);
        expect(plugin.made("upload_hash")).toEqual([{ id: begun[0].id, bytes: "" }]);
    });

    it("keeps for contracts when that is chosen", async () => {
        const plugin = new FakePlugin().folder("alice", "/");
        await prepare(plugin, planOf([{ file: fileOf("code.wasm", 9), name: "code.wasm" }], "/"), TIER.contracts);
        expect(plugin.made("upload_begin")[0].tier).toBe(0);
    });

    it("continues a failed upload with upload_next again: what was stored is not sent again", async () => {
        const plugin = new FakePlugin().folder("alice", "/");
        const file = fileOf("a.bin", 5 << 20);
        const [one] = await prepare(plugin, planOf([{ file, name: file.name }], "/"), TIER.pages);
        plugin.failing.set("upload_send", "the connection was lost");
        await expect(send(plugin, one.id, file)).rejects.toThrow("the connection was lost");
        expect(await send(plugin, one.id, file)).toBe(true);
        const offsets = plugin.made("upload_send").map((args) => args.offset);
        // The first piece was refused once and sent once more; nothing stored is sent twice.
        expect(offsets).toEqual([0, 0, 2 << 20, 4 << 20]);
    });

    it("asks the cost of many files 64 at a time and adds it up", async () => {
        const plugin = new FakePlugin().folder("alice", "/");
        const picked = Array.from({ length: 70 }, (_, i) => ({ file: fileOf(`f${i}.txt`, 10, i), name: `f${i}.txt` }));
        const begun = await prepare(plugin, planOf(picked, "/"), TIER.pages);
        const cost = await estimate(plugin, begun.map((one) => one.id));
        expect(plugin.made("estimate_upload").map((args) => (args.uploads as string[]).length)).toEqual([64, 6]);
        expect(cost.bytes).toBe(70 * 50);
    });

    it("cancels what was begun", async () => {
        const plugin = new FakePlugin().folder("alice", "/");
        const begun = await prepare(plugin, planOf([{ file: fileOf("a", 1), name: "a" }, { file: fileOf("b", 1), name: "b" }], "/"), TIER.pages);
        await cancel(plugin, begun.map((one) => one.id));
        expect(plugin.made("upload_cancel")).toEqual(begun.map((one) => ({ id: one.id })));
        expect(plugin.uploadsById.size).toBe(0);
    });
});

describe("a dropped folder becomes one publish", () => {
    it("stores each file with no path, then publishes the tree once", async () => {
        const plugin = new FakePlugin().folder("alice", "/site").file("alice", "/site/old.html", 3);
        const picked = await pickedOfEntries([
            dir("mysite", [leaf(fileOf("index.html", 100, 1)), dir("css", [leaf(fileOf("main.css", 50, 2))])]),
        ]);
        const plan = inPlaceOf(planOf(picked, "/site"), "/site");
        const begun: Begun[] = await prepare(plugin, plan, TIER.pages);
        // Stored, in no folder yet.
        expect(plugin.made("upload_begin").map((args) => args.path)).toEqual(["", ""]);
        for (const one of begun) await send(plugin, one.id, one.file);
        expect(plugin.names("alice", "/site")).toEqual(["old.html"]);

        await publish(plugin, plan.trees[0], begun);
        expect(plugin.made("publish")).toEqual([
            {
                files: [
                    { path: "index.html", handle: begun[0].handle, encoding: "" },
                    { path: "css/main.css", handle: begun[1].handle, encoding: "" },
                ],
                path: "/site",
            },
        ]);
        // The site switched in one step: what was there is gone.
        expect(plugin.names("alice", "/site")).toEqual(["css", "index.html"]);
        expect(plugin.names("alice", "/site/css")).toEqual(["main.css"]);
    });
});

describe("the rows", () => {
    it("renames with a move within the folder", async () => {
        const plugin = new FakePlugin().file("alice", "/site/a.txt", 1);
        await rename(plugin, "/site", "a.txt", "b.txt");
        expect(plugin.made("move_to")).toEqual([{ from: "/site/a.txt", to: "/site/b.txt" }]);
    });
    it("moves into a folder under the same name", async () => {
        const plugin = new FakePlugin().file("alice", "/a.txt", 1).folder("alice", "/photos");
        await moveInto(plugin, "/a.txt", "/photos");
        expect(plugin.made("move_to")).toEqual([{ from: "/a.txt", to: "/photos/a.txt" }]);
        expect(plugin.names("alice", "/photos")).toEqual(["a.txt"]);
    });
    it("renames, moves and downloads a file whose name begins with # or has one in it by that name", async () => {
        const bytes = new Uint8Array([1, 2, 3, 4, 5]);
        const plugin = new FakePlugin().file("alice", "/to/#lahl5g6q6hxia", bytes).file("alice", "/to/a#b", 2).folder("alice", "/to/#box");
        const got = await download(plugin, "alice", "/to/#lahl5g6q6hxia");
        expect(plugin.made("download_open")).toEqual([{ account: "alice", path: "/to/#lahl5g6q6hxia" }]);
        expect(Array.from(got!.parts[0])).toEqual([1, 2, 3, 4, 5]);
        await rename(plugin, "/to", "a#b", "#b");
        await moveInto(plugin, "/to/#lahl5g6q6hxia", "/to/#box");
        expect(plugin.made("move_to")).toEqual([
            { from: "/to/a#b", to: "/to/#b" },
            { from: "/to/#lahl5g6q6hxia", to: "/to/#box/#lahl5g6q6hxia" },
        ]);
        expect(plugin.names("alice", "/to/#box")).toEqual(["#lahl5g6q6hxia"]);
    });
    it("downloads part by part and closes", async () => {
        const bytes = new Uint8Array((3 << 20) + 5).map((_, i) => i & 0xff);
        const plugin = new FakePlugin().file("bob", "/big.bin", bytes);
        const seen: number[] = [];
        const got = await download(plugin, "bob", "/big.bin", (have) => seen.push(have));
        expect(plugin.made("download_open")).toEqual([{ account: "bob", path: "/big.bin" }]);
        expect(plugin.made("download_chunk").map((args) => args.index)).toEqual([0, 1, 2, 3]);
        expect(plugin.made("download_close")).toHaveLength(1);
        expect(got!.parts.reduce((sum, part) => sum + part.length, 0)).toBe(bytes.length);
        expect(seen[seen.length - 1]).toBe(bytes.length);
        expect(await download(plugin, "bob", "/nothing")).toBeNull();
    });
});
