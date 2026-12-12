// What the unit tests have in place of the supervisor's library (which
// needs a browser to be loaded at all): the one part of it this page's
// tested code RUNS, `openSettings`, which is plain code and is the
// library's own file. The plugin, the dock and the account module are
// reached only from main.tsx, which no test loads.
export { openSettings, settingsPath } from "../../../../CommonApi/common/packages/common-lib/src/settings";
