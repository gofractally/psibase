// THE DOCK'S LIVE QUERIES ARE PREPARED WHEN ITS PAGE IS BUILT.
//
// `import artifact from "./queries/<app>/<name>.graphql"` gives the query prepared against the schema the client
// plugin of `<app>` publishes (its `schema.bin`: `SCHEMAS`, below): the artifact psio's `loadPrepared` makes request
// bytes from and reads answers with. A query is kept in the folder named after the app it is asked of (the dock asks
// each app's plugin as that app's own view: src/carry.ts `live`). The compiler (psio's `prepareArtifact`) runs here,
// in the build; the page ships neither a parser nor a compiler. A text that does not fit the schema stops the build
// with the compiler's words; a page built against a schema the plugin no longer has is answered "other definitions",
// not misread.
import fs from "fs";
import path from "path";
import type { Plugin } from "vite";

import { loadSchema, prepareArtifact } from "../../../../external/psio/js/src/index";

/** The schema each app's client plugin publishes, by the app's account name. */
const SCHEMAS: Record<string, string> = {
    appstore: path.resolve(__dirname, "../../AppStore/client-plugin/api/schema.bin"),
    contacts: path.resolve(__dirname, "../../Contacts/client-plugin/api/schema.bin"),
    profiles: path.resolve(__dirname, "../../Profiles/client-plugin/api/schema.bin"),
    tokens: path.resolve(__dirname, "../../Tokens/client-plugin/api/schema.bin"),
    vserver: path.resolve(__dirname, "../../../system/VirtualServer/client-plugin/schema.bin"),
};

export const pqlPrepared = (): Plugin => ({
    name: "home-pql-prepared",
    enforce: "pre",
    load(id) {
        const file = id.split("?")[0];
        if (!file.endsWith(".graphql")) return null;
        const named = path.relative(__dirname, file);
        const published = SCHEMAS[path.basename(path.dirname(file))];
        if (!published) this.error(`${named} is in no folder named after an app whose plugin's schema is known here`);
        this.addWatchFile(published);
        const schema = loadSchema(new Uint8Array(fs.readFileSync(published)));
        let artifact;
        try {
            artifact = prepareArtifact(schema, fs.readFileSync(file, "utf8"));
        } catch (e) {
            this.error(`${named} does not fit the plugin's schema: ${(e as Error)?.message ?? e}`);
        }
        return `export default ${JSON.stringify(artifact)};`;
    },
});
