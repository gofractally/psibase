// THE DOCK'S QUERIES ARE PREPARED WHEN ITS PAGE IS BUILT.
//
// `import artifact from "./queries/<app>/<name>.graphql"` gives the query prepared against the schema published for
// `<app>` (a `schema.bin`: `SCHEMAS`, below): the artifact psio's `loadPrepared` makes request bytes from and reads
// answers with. A query is kept in the folder named after the app it is asked of. The dock's LIVE queries are asked
// of an app's client plugin, as that app's own view (src/carry.ts `live`), and are prepared against the schema the
// plugin publishes. ONE query is asked of a service itself, through the dock's own host: branding's, for the
// network's profile (src/brand.ts), prepared against the schema the service publishes. The compiler (psio's
// `prepareArtifact`) runs here, in the build; the page ships neither a parser nor a compiler. A text that does not
// fit the schema stops the build with the compiler's words; a page built against a schema that is no longer the
// published one is answered "other definitions", not misread.
import fs from "fs";
import path from "path";
import type { Plugin } from "vite";

import { loadSchema, prepareArtifact } from "../../../../external/psio/js/src/index";

/**
 * The schema published for each app, by the app's account name: its client plugin's, and for branding, which the
 * dock asks through its own host and not through a plugin, the service's own.
 */
const SCHEMAS: Record<string, string> = {
    accounts: path.resolve(__dirname, "../../../system/Accounts/client-plugin/api/schema.bin"),
    appstore: path.resolve(__dirname, "../../AppStore/client-plugin/api/schema.bin"),
    branding: path.resolve(__dirname, "../../Branding/schema.bin"),
    profiles: path.resolve(__dirname, "../../Profiles/client-plugin/api/schema.bin"),
};

export const pqlPrepared = (): Plugin => ({
    name: "home-pql-prepared",
    enforce: "pre",
    load(id) {
        const file = id.split("?")[0];
        if (!file.endsWith(".graphql")) return null;
        const named = path.relative(__dirname, file);
        const published = SCHEMAS[path.basename(path.dirname(file))];
        if (!published) this.error(`${named} is in no folder named after an app whose schema is known here`);
        this.addWatchFile(published);
        const schema = loadSchema(new Uint8Array(fs.readFileSync(published)));
        let artifact;
        try {
            artifact = prepareArtifact(schema, fs.readFileSync(file, "utf8"));
        } catch (e) {
            this.error(`${named} does not fit the published schema: ${(e as Error)?.message ?? e}`);
        }
        return `export default ${JSON.stringify(artifact)};`;
    },
});
