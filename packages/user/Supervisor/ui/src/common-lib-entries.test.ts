// @vitest-environment node
// THE SHARED LIBRARY'S ENTRIES AND THE FORMAT LIBRARY (packages/user/CommonApi/common/packages/common-lib): which
// of the library's entries takes the format library with it. The main entry (src/index.ts, the served
// `common-lib.js`) must not: the head a signer reads is one record, and its reader, which is the format library's,
// is the entry `./tapos` (src/tapos.ts with src/signing-head.ts) and no other's.
//
// THE BUNDLER ITSELF IS ASKED: each entry is built as the library's own build builds it (vite, library mode), with
// nothing written, and the modules the bundler parsed for it are the entry's graph. No source text is read here.
import { resolve } from "node:path";
import { build } from "vite";
import { beforeAll, describe, expect, it } from "vitest";

const TREE = resolve(import.meta.dirname, "../../../../..");
const LIBRARY = resolve(TREE, "packages/user/CommonApi/common/packages/common-lib");
/** The format library's sources, as the library reaches them: by their path in the tree. */
const FORMAT_LIBRARY = resolve(TREE, "external/psio/js/src") + "/";

/** Every module the bundler parsed to build `entry` (a file of the library's src): the entry's graph, files of this tree only. */
const graphOf = async (entry: string): Promise<string[]> => {
    const parsed = new Set<string>();
    await build({
        configFile: false,
        root: LIBRARY,
        logLevel: "silent",
        build: { write: false, minify: false, lib: { entry: resolve(LIBRARY, "src", entry), formats: ["es"], fileName: "graph" } },
        plugins: [
            {
                name: "the-entrys-graph",
                moduleParsed: (module) => {
                    parsed.add(module.id);
                },
            },
        ],
    });
    return [...parsed].filter((id) => id.startsWith(TREE + "/")).sort();
};
/** The library's own modules of a graph, by their names under src. */
const ownOf = (graph: string[]) => graph.filter((id) => id.startsWith(LIBRARY + "/src/")).map((id) => id.slice((LIBRARY + "/src/").length));
const formatLibraryOf = (graph: string[]) => graph.filter((id) => id.startsWith(FORMAT_LIBRARY));

describe("the shared library's entries and the format library", () => {
    let main: string[] = [];
    let tapos: string[] = [];
    beforeAll(async () => {
        main = await graphOf("index.ts");
        tapos = await graphOf("tapos.ts");
    }, 120_000);

    it("the main entry's graph reaches no file of the format library, nor the head's reader, nor tapos.ts", () => {
        // (The graph is the main entry's: its own first file and the transaction's bytes are in it.)
        expect(ownOf(main)).toEqual(expect.arrayContaining(["index.ts", "transaction-bytes.ts", "rpc.ts"]));
        expect([...formatLibraryOf(main), ...ownOf(main).filter((name) => name === "signing-head.ts" || name === "tapos.ts")]).toEqual([]);
    });

    it("the entry `./tapos` is tapos.ts, the head's reader and the two modules they build on, and nothing else of the library", () => {
        expect(ownOf(tapos)).toEqual(["refusal.ts", "signing-head.ts", "tapos.ts", "transaction-bytes.ts"]);
    });

    it("the entry `./tapos` is where the format library is taken: by the head's reader", () => {
        expect(formatLibraryOf(tapos)).toContain(FORMAT_LIBRARY + "index.ts");
    });
});
