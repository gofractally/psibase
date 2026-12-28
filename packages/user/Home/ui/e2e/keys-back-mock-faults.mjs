// THE KEYBOARD COMES BACK TO HOME, ON THE MOCK PAGE, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks
// page (keys-back-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what
// it says: mock-faults.mjs. (The rule's own tests have their faults in src/keys-back.faults.mjs; Home's own page is
// walked with faults by keys-back-faults.mjs.)
//
//   node e2e/keys-back-mock-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** The rule. */
const RULE = "src/keys-back.ts";
/** The dummy-hooks page's own: where it applies the rule. */
const MOCK = "src/launcher-mock.tsx";

const ASKS = "if (!frame.contains(deps.at())) return;";
const LETS_GO = "        deps.ground.blur();\n";
const ABLE = '        plain.setAttribute("tabindex", "-1");\n';
const UNABLE = '        plain.removeAttribute("tabindex");\n';

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    { name: "the keyboard is never taken back", file: RULE, find: ASKS, put: "return;" },
    { name: "only the page's own element counts, not a frame in it", file: RULE, find: ASKS, put: "if ((frame as unknown) !== deps.at()) return;" },
    { name: "the stage keeps the keyboard", file: RULE, find: LETS_GO, put: "" },
    { name: "the stage is drawn without the rule: a page that is no longer in front keeps the keyboard", file: MOCK, find: "        if (app !== view) notShown(frame);\n", put: "" },
    { name: "the stage is never made able to take the keyboard", file: RULE, find: ABLE, put: "" },
    { name: "the stage stays able to take the keyboard once it has let go", file: RULE, find: UNABLE, put: "" },
];

await faultRun({ faults: FAULTS, walk: "keys-back-mock.mjs", me: "keys-back-mock-faults.mjs", scratchName: "keys-back-mock-faults" });
