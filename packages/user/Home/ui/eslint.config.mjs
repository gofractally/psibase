import rootConfig from "../../../eslint.config.mjs";

// THE DOCK'S SOURCES NAME NO STORAGE OF THE BROWSER. What the dock keeps on a device is filed by network and goes
// through one door (src/by-network.ts, opened over the browser's stores in src/kept.ts): a read or a write under a
// name with no chain id in it, written into a source by accident, fails here.
// The three sources left out are where a storage is named on purpose, each saying why where it does: kept.ts (the
// door itself), brand.ts (the network's own record, which carries the chain's id inside it) and pwa.ts (two marks
// that hold nothing of an account). One line more names one on purpose and says so where it stands: main.ts
// `tabKeeper`.
const throughTheDoor = "What the dock keeps is filed by network: read and write it through `kept.local` or `kept.tab` (src/kept.ts).";

export default [
    ...rootConfig,
    {
        files: ["src/**/*.ts"],
        ignores: ["src/**/*.test.ts", "src/kept.ts", "src/brand.ts", "src/pwa.ts"],
        rules: {
            "no-restricted-globals": ["error", { name: "localStorage", message: throughTheDoor }, { name: "sessionStorage", message: throughTheDoor }],
            "no-restricted-properties": [
                "error",
                { object: "window", property: "localStorage", message: throughTheDoor },
                { object: "window", property: "sessionStorage", message: throughTheDoor },
            ],
        },
    },
];
