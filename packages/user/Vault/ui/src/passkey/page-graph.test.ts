// @vitest-environment node
// WHAT THE PASSKEY PAGE'S SCRIPT TAKES WITH IT AT ONCE, AND WHAT IT ASKS FOR WHEN ITS CODE RUNS (src/passkey/page.ts,
// the script passkey.html names). The reader of the chain's signing head is the format library's (common-lib
// signing-head.ts, reached by the library's entry `./tapos`), and of everything this page does only a sign-up that
// goes into an app reads a head here. So the script does not take the reader with it: signing.ts asks for the entry
// when such a sign-up starts (`headReader`), and every other visit to the page never loads it.
//
// THE BUNDLER ITSELF IS ASKED (as Supervisor ui's common-lib-entries.test.ts asks it): the script is built with
// nothing written, by a configuration of this test's own (not the package's vite.config.mts, whose plugins write
// into the package's built files), with the one alias the package's build gives the entry (packages/vite.shared.ts)
// and the one it gives the run time of a prepared query (the package's vite.config.mts: the script reads an account's
// record with one, cli-login/chain-record.ts).
// Each module's edges are the bundler's own account of them: what the module imports where it stands, and what it
// asks for when its code runs. No source text is read here.
import { resolve } from "node:path";
import { build } from "vite";
import { beforeAll, describe, expect, it } from "vitest";

const TREE = resolve(import.meta.dirname, "../../../../../..");
const UI = resolve(TREE, "packages/user/Vault/ui");
const LIBRARY = resolve(TREE, "packages/user/CommonApi/common/packages/common-lib/src") + "/";
/** The format library's sources, as the shared library reaches them: by their path in the tree. */
const FORMAT_LIBRARY = resolve(TREE, "external/psio/js/src") + "/";
const SCRIPT = resolve(UI, "src/passkey/page.ts");
const SIGNING = resolve(UI, "src/passkey/signing.ts");
/** The reader of a head and what brings it: the library's entry `./tapos`, the reader's module, the format library's first file. */
const ENTRY = LIBRARY + "tapos.ts";
const READER = [FORMAT_LIBRARY + "index.ts", LIBRARY + "signing-head.ts", ENTRY];

/** Of each module the bundler parsed for the script: what it imports where it stands (`atOnce`) and what it asks for when its code runs (`later`). */
const edges = new Map<string, { atOnce: readonly string[]; later: readonly string[] }>();

beforeAll(async () => {
    await build({
        configFile: false,
        root: UI,
        logLevel: "silent",
        resolve: {
            alias: [
                { find: /^@psibase\/common-lib\/tapos$/, replacement: ENTRY },
                { find: /^psio\/pql-runtime$/, replacement: FORMAT_LIBRARY + "pql-runtime.ts" },
            ],
        },
        build: { write: false, minify: false, rollupOptions: { input: SCRIPT } },
        plugins: [
            {
                name: "the-scripts-edges",
                buildEnd() {
                    for (const id of this.getModuleIds()) {
                        const module = this.getModuleInfo(id);
                        if (module) edges.set(id, { atOnce: module.importedIds, later: module.dynamicallyImportedIds });
                    }
                },
            },
        ],
    });
}, 120_000);

/** Everything the script takes at once: itself and, edge by edge, what each module imports where it stands; never what one asks for when its code runs. */
const takenAtOnce = (): string[] => {
    const taken = new Set<string>();
    const take = (id: string) => {
        if (taken.has(id)) return;
        taken.add(id);
        for (const next of edges.get(id)?.atOnce ?? []) take(next);
    };
    take(SCRIPT);
    return [...taken];
};

describe("the passkey page's script and the reader of the chain's head", () => {
    it("WHAT THE SCRIPT TAKES AT ONCE has its own signing and the transaction's bytes, and NOT the format library's index, not signing-head.ts, not tapos.ts", () => {
        const atOnce = takenAtOnce();
        expect({
            signing: atOnce.includes(SIGNING),
            transactionBytes: atOnce.includes(LIBRARY + "transaction-bytes.ts"),
            reader: READER.filter((id) => atOnce.includes(id)),
        }).toEqual({ signing: true, transactionBytes: true, reader: [] });
    });

    it("THE ENTRY `./tapos` IS ASKED FOR WHEN THE CODE RUNS, by signing.ts and by no other module of the script", () => {
        expect([...edges].filter(([, { later }]) => later.includes(ENTRY)).map(([id]) => id)).toEqual([SIGNING]);
    });
});
