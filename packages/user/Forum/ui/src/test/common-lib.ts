// What the unit tests have in place of the supervisor's library (which
// needs a browser to be loaded at all): its name for the plugin, and
// nothing behind it. No test calls the plugin.
export const clientPlugin = (): never => {
    throw new Error("the unit tests have no plugin");
};
