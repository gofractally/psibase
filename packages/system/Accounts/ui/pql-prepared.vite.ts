// A PAGE'S QUERIES ARE PREPARED WHEN THE PAGE IS BUILT (as packages/user/Profiles/ui does).
//
// `import artifact from "./queries/requests.graphql"` gives the query prepared against the schema accounts' client
// plugin publishes (../client-plugin/api/schema.bin): the artifact psio's `loadPrepared` makes request bytes from
// and reads answers with. The compiler (psio's `prepareArtifact`) runs here, in the build; the page ships neither a
// parser nor a compiler. A text that does not fit the schema stops the build with the compiler's words; a page built
// against a schema the plugin no longer has is answered "other definitions", not misread.
import fs from "fs";
import path from "path";
import type { Plugin } from "vite";

import { loadSchema, prepareArtifact } from "../../../../external/psio/js/src/index";

const SCHEMA = path.resolve(__dirname, "../client-plugin/api/schema.bin");

export const pqlPrepared = (): Plugin => ({
    name: "accounts-pql-prepared",
    enforce: "pre",
    // The SDK imports precompiled artifacts. In the workspace use the
    // active PSIO runtime and compile the same queries against the live schema.
    resolveId(id, from) {
        if (!from || !id.startsWith(".")) return;
        const file = path.resolve(path.dirname(from), id);
        if (file === path.resolve(__dirname, "psio/pql-prepared.js"))
            return path.resolve(__dirname, "../../../../external/psio/js/src/pql-prepared.ts");
        if (path.dirname(file) === path.resolve(__dirname, "src/generated"))
            return path.resolve(__dirname, "src/queries", path.basename(file) + ".graphql");
    },
    load(id) {
        const file = id.split("?")[0];
        if (!file.endsWith(".graphql")) return null;
        this.addWatchFile(SCHEMA);
        const schema = loadSchema(new Uint8Array(fs.readFileSync(SCHEMA)));
        let artifact;
        try {
            artifact = prepareArtifact(schema, fs.readFileSync(file, "utf8"));
        } catch (e) {
            this.error(`${path.relative(__dirname, file)} does not fit the plugin's schema: ${(e as Error)?.message ?? e}`);
        }
        return `export default ${JSON.stringify(artifact)};`;
    },
});
