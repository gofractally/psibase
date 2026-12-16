// What the unit tests have in place of the supervisor's library (which
// needs a browser to be loaded at all): its name for the plugin, and
// nothing behind it. The page under test is given a plugin of the test's
// own (./fake-plugin.ts); only main.tsx reaches the real one.
export const clientPlugin = (): never => {
    throw new Error("the unit tests have no plugin");
};
