import { describe, expect, it } from "vitest";

import { Files, MAX_READ } from "./files";
import { toHex } from "./module";

const file = (name: string, text: string, within = "") => {
    const bytes = new TextEncoder().encode(text);
    return { name, size: bytes.length, webkitRelativePath: within, slice: (start: number, end: number) => new Blob([bytes.slice(start, end)]) };
};
const hex = (text: string) => toHex(new TextEncoder().encode(text));

describe("the user's own files, on the page", () => {
    it("what the user chose gets numbers; a file of a chosen folder says where it is beneath it, and nothing says where it is on the device", () => {
        const files = new Files(() => undefined);
        const chosen = files.add([file("a.txt", "hello"), file("main.css", "x", "site/css/main.css")]);
        expect(chosen).toEqual([
            { key: 1, name: "a.txt", path: "a.txt", size: 5 },
            { key: 2, name: "main.css", path: "site/css/main.css", size: 1 },
        ]);
    });
    it("is read in pieces by its number, never past its end", async () => {
        const files = new Files(() => undefined);
        const [{ key }] = files.add([file("a.txt", "hello world")]);
        expect(JSON.parse(await files.serve("read_file", { key, offset: 0, length: 5 }))).toBe(hex("hello"));
        expect(JSON.parse(await files.serve("read_file", { key, offset: 6, length: 100 }))).toBe(hex("world"));
        expect(JSON.parse(await files.serve("read_file", { key, offset: 11, length: 4 }))).toBe("");
        expect(JSON.parse(await files.serve("read_file", { key, offset: 400, length: 4 }))).toBe("");
        expect(JSON.parse(await files.serve("file_info", { key }))).toEqual({ name: "a.txt", path: "a.txt", size: 11 });
        expect(MAX_READ).toBe(4 << 20);
    });
    it("REFUSED: a number nobody was given, a read that does not say where", async () => {
        const files = new Files(() => undefined);
        files.add([file("a.txt", "hello")]);
        for (const key of [0, 2, -1, 1.5, "1x", undefined])
            for (const method of ["read_file", "file_info", "write_file", "finish_file"])
                await expect(files.serve(method, { key, offset: 0, length: 1, bytes: "" }), `${method} ${key}`).rejects.toThrow("no such file was chosen");
        await expect(files.serve("read_file", { key: 1, offset: -1, length: 1 })).rejects.toThrow("where to read is not said");
        await expect(files.serve("read_file", { key: 1, offset: 0 })).rejects.toThrow("where to read is not said");
        // A chosen file is not one to write, and the other way round.
        await expect(files.serve("write_file", { key: 1, offset: 0, bytes: "00" })).rejects.toThrow("no such file was chosen");
    });
    it("a file to keep is saved by the browser when it is whole, under a plain name; with a gap it is not", async () => {
        const saved: [string, string][] = [];
        const files = new Files((name, parts) => void saved.push([name, parts.map((p) => new TextDecoder().decode(p)).join("")]));
        const kept = files.keep("../../etc/report.txt");
        expect(kept.name).toBe("_.._etc_report.txt");
        await files.serve("write_file", { key: kept.key, offset: 5, bytes: hex(" world") });
        await files.serve("write_file", { key: kept.key, offset: 0, bytes: hex("hello") });
        await files.serve("finish_file", { key: kept.key });
        expect(saved).toEqual([["_.._etc_report.txt", "hello world"]]);
        await expect(files.serve("finish_file", { key: kept.key })).rejects.toThrow("no such file was chosen");
        const gap = files.keep("b");
        await files.serve("write_file", { key: gap.key, offset: 3, bytes: hex("x") });
        await expect(files.serve("finish_file", { key: gap.key })).rejects.toThrow("do not make a whole");
        expect(saved).toHaveLength(1);
    });
});
