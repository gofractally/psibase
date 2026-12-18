import path from "path";
import { fileURLToPath } from "url";

// The tests of ui/ read recorded bytes (recorded/) with the generated module:
// without a browser, a node or a chain.
//
// This file is beside ui/ and not in it: the runner writes a file next to
// its configuration while it loads it, and a file made in ui/ is a change
// to the page's directory, after which the next build asks whether the
// page must be built again. A test run is to leave the build as it was.
// (A plain object, with no import of the runner: this directory is no
// workspace, and so has no packages of its own to import.)
export default {
    root: path.join(path.dirname(fileURLToPath(import.meta.url)), "ui"),
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
};
