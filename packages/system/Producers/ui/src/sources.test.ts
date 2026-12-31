import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const SRC = __dirname;
const PACKAGES = path.resolve(SRC, "../../../..");
const SHARED = path.join(PACKAGES, "shared-ui");

const filesUnder = (folder: string): string[] =>
    fs.readdirSync(folder, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? filesUnder(path.join(folder, entry.name)) : [path.join(folder, entry.name)]));
const read = (file: string) => fs.readFileSync(file, "utf8");
const short = (file: string) => path.relative(PACKAGES, file).split(path.sep).join("/");

const OWN = filesUnder(SRC).filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file) && !/\.d\.ts$/.test(file) && !/[\\/](test|generated)[\\/]/.test(file));

const NAMED = /(?:import|export)\s[^"'`;]*?from\s*["']([^"']+)["']|import\s*["']([^"']+)["']|import\(\s*["']([^"']+)["']\s*\)/g;
const namedBy = (file: string) => Array.from(read(file).matchAll(NAMED), (match) => match[1] ?? match[2] ?? match[3]);

const fileOf = (from: string, name: string): string | null => {
    const base = name.startsWith("@/") ? path.join(SRC, name.slice(2)) : name.startsWith("@shared/") ? path.join(SHARED, name.slice(8)) : name.startsWith(".") ? path.resolve(path.dirname(from), name) : null;
    if (base === null) return null;
    for (const end of ["", ".ts", ".tsx", "/index.ts", "/index.tsx"]) {
        if (fs.existsSync(base + end) && fs.statSync(base + end).isFile()) return base + end;
    }
    throw new Error(`${short(from)} names ${name}, which is no file`);
};

const reached = () => {
    const files = new Set<string>();
    const packages = new Set<string>();
    const queries = new Set<string>();
    const walk = (file: string) => {
        if (files.has(file)) return;
        files.add(file);
        if (!/\.(ts|tsx|mts|js|jsx|mjs)$/.test(file)) return;
        for (const name of namedBy(file)) {
            const query = /^@\/generated\/(.+)\.pql$/.exec(name);
            if (query) {
                queries.add(query[1]);
                continue;
            }
            const to = fileOf(file, name);
            if (to) walk(to);
            else packages.add(name);
        }
    };
    walk(path.join(SRC, "main.tsx"));
    return { files: [...files].map(short).sort(), packages: [...packages].sort(), queries: [...queries].sort() };
};

const having = (pattern: RegExp) => OWN.filter((file) => pattern.test(read(file))).map(short);

describe("what the page is made of", () => {
    it("reaches every file of its own from its entry", () => {
        expect(OWN.length).toBeGreaterThan(15);
        expect(OWN.map(short).filter((file) => !reached().files.includes(file))).toEqual([]);
    });

    it("imports four packages and no other", () => {
        expect(reached().packages).toEqual(["@psibase/common-lib", "psio/pql-runtime", "react", "react-dom/client"]);
    });

    it("imports nothing of the old path: no plugin of it, no supervisor call, no GraphQL helper, nothing of Config", () => {
        const old = /shared-ui\/lib\/(plugins|staging|graphql|supervisor)|shared-ui\/.*(supervisor|graphql|get-producers)|^user\/Config\//i;
        expect(reached().files.filter((file) => old.test(file))).toEqual([]);
        expect(reached().files.filter((file) => file.startsWith("shared-ui/"))).toEqual(["shared-ui/components/theme-provider.tsx", "shared-ui/styles/globals.css"]);
    });

    it("asks with the prepared queries of src/queries, each of them and no other", () => {
        const prepared = fs
            .readdirSync(path.join(SRC, "queries"))
            .filter((name) => name.endsWith(".graphql"))
            .map((name) => name.slice(0, -".graphql".length))
            .sort();
        expect(prepared).toHaveLength(13);
        expect(reached().queries).toEqual(prepared);
    });
});

describe("what the page's sources never hold", () => {
    it("no GraphQL text and no query file read at run time", () => {
        expect(having(/\b(query|mutation|subscription)\s*[({]/)).toEqual([]);
        expect(having(/\bgql\b|graphql/i)).toEqual([]);
    });

    it("no request of its own and no call into the old path", () => {
        expect(having(/\bfetch\s*\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon|postMessage/)).toEqual([]);
        expect(having(/getSupervisor|functionCall|supervisor/i)).toEqual([]);
    });

    it("no timer and no reading of a clock", () => {
        expect(having(/setTimeout|setInterval|requestAnimationFrame|requestIdleCallback|Date\.now|new Date\(\s*\)|performance\.now/)).toEqual([]);
    });

    it("no style written on an element", () => {
        expect(having(/\bstyle=/)).toEqual([]);
    });

    it("no run of hex written for a person", () => {
        expect(having(/toString\(16\)|\.toHex\(|["'`]0x/)).toEqual([]);
    });
});

describe("the entry", () => {
    const lines = read(path.join(SRC, "main.tsx"))
        .split("\n")
        .filter((line) => line.trim() !== "" && !line.trim().startsWith("//"));

    it("loads the node's library before anything else", () => {
        expect(lines[0]).toBe('import { clientPlugin, dock, onlyInHome } from "@psibase/common-lib";');
    });

    it("runs nothing of the page outside Home's frame: its last statement is the gate, and nothing else runs at the top", () => {
        expect(lines[lines.length - 1]).toBe("if (!onlyInHome()) start();");
        const top = lines.filter((line) => !/^\s/.test(line));
        expect(top.filter((line) => !/^import\s/.test(line))).toEqual(["const start = () => {", "};", "if (!onlyInHome()) start();"]);
    });
});

describe("the i beside a figure", () => {
    it("names a section that How this works has", () => {
        const sections = Array.from(read(path.join(SRC, "views/other.tsx")).matchAll(/\n {8}id: "([a-z-]+)",\n {8}title: /g), (match) => match[1]);
        expect(sections.length).toBeGreaterThan(5);
        const named = OWN.flatMap((file) => Array.from(read(file).matchAll(/section="([a-z-]+)"/g), (match) => `${short(file)}: ${match[1]}`));
        expect(named.length).toBeGreaterThan(10);
        expect(named.filter((one) => !sections.includes(one.split(": ")[1]))).toEqual([]);
    });
});
