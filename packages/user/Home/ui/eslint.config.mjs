import rootConfig from "../../../eslint.config.mjs";

// THE ADDRESS DECIDES THE VIEW, BY CONSTRUCTION (src/place.ts): the tab's address is read, and its history written,
// in that one file. Anywhere else in the page's sources the browser's own `history` and the parts of `location` that
// say where the tab is are refused here, so that no view can be picked, and no entry made, behind that file's back.
// (`location.protocol`, `.host`, `.hostname`, `.origin` and `.reload()` say or change nothing of the place and stay.)
// NOT HELD TO IT: the tests, and the sources of this package's OTHER documents, which are no part of the page (the
// "ways to use" page, the opener, the service worker, the mocks' own pages).
const ONE_WRITER = "The tab's address and its history are read and written in src/place.ts only (the address decides the view): use `place` from there.";
const HISTORY = "/^(pushState|replaceState|back|forward|go|state)$/";
const ADDRESS = "/^(pathname|search|hash|href|assign|replace)$/";

export default [
    // (What this package's other builds leave beside `dist`: pages built for a walk, and a faults run's copies. No sources.)
    { ignores: ["mock-dist", "mock-build", "played-dist", ".tmp"] },
    ...rootConfig,
    {
        files: ["src/**/*.ts", "src/**/*.tsx"],
        ignores: ["src/place.ts", "src/**/*.test.ts", "src/**/*.test.tsx", "src/ways.ts", "src/opener.ts", "src/sw.ts", "src/launcher-mock.tsx", "src/*-mock.ts"],
        rules: {
            "no-restricted-syntax": [
                "error",
                { selector: `MemberExpression[object.name='history'][property.name=${HISTORY}]`, message: ONE_WRITER },
                { selector: `MemberExpression[object.property.name='history'][property.name=${HISTORY}]`, message: ONE_WRITER },
                { selector: `MemberExpression[object.name='location'][property.name=${ADDRESS}]`, message: ONE_WRITER },
                { selector: `MemberExpression[object.property.name='location'][property.name=${ADDRESS}]`, message: ONE_WRITER },
            ],
        },
    },
];
