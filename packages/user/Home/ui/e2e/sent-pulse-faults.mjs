// THE ACCOUNT BUTTON'S PULSE WHEN A TRANSACTION GOES OUT, WITH FAULTS PLANTED: which checks of the walk of the
// dummy-hooks page (sent-pulse-mock.mjs) does each fault turn red, and is there a fault for every check? How it is
// run, and what it says: mock-faults.mjs.
//
//   node e2e/sent-pulse-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** Home's style sheet, the pulse, the listener, and the dummy-hooks page's picture of them. */
const DOCK = "src/dock.css";
const PULSE = "src/sent-pulse.ts";
const HEARD = "src/sent-heard.ts";
const MOCK = "src/sent-pulse-mock.ts";

/** The style sheet's lines: the first value's rule and its keyframes (a part's first send sets it), reduced motion, and the spoken line. */
const RULE_A = `#me[data-sent="a"] { animation: sent-a 1s ease-out; }`;
const RING = "box-shadow: inset 0 0 0 2px var(--role, var(--acc));";
const KEYFRAMES_A = `@keyframes sent-a { from { background-color: color-mix(in srgb, var(--role, var(--acc)) 34%, transparent); ${RING} } }`;
const REDUCED = "@media (prefers-reduced-motion: reduce) { #me[data-sent] { animation-timing-function: step-end; } }";
const SPOKEN = "#sent-said { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; border: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }";
/** The pulse's lines: what takes the attribute off, the two listeners, the value a send sets, where it sets it, and the line's words. */
const DOWN = `        deps.on.removeAttribute(SENT_ATTR);\n        deps.say("");\n`;
const AT_END = `    deps.on.addEventListener("animationend", settle);\n`;
const AT_CANCEL = `    deps.on.addEventListener("animationcancel", settle);\n`;
const NEXT = `(last === "a" ? "b" : "a")`;
const SET = `            deps.on.setAttribute(SENT_ATTR, last);\n`;
const SAY = `            if (!background) deps.say(SENT_WORDS);\n`;
const PASSED = `        if (heard) pulse.sent(heard.background);\n`;
const STATE = `    const path = state[1] ? ROLE : [];\n`;

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- the style sheet ----
    { name: "the keyframes' name is misspelt in the rule: no animation", file: DOCK, find: RULE_A, put: RULE_A.replace("sent-a 1s", "sent-aa 1s") },
    { name: "the pulse is on the button's picture, which the bar's draw makes anew, and not on the button", file: DOCK, find: RULE_A, put: RULE_A.replace(`#me[data-sent="a"]`, `#me[data-sent="a"] .avatar`) },
    { name: "reduced motion is not honoured: the pulse fades all the same", file: DOCK, find: REDUCED, put: "" },
    { name: "the ring is the bar's own colour", file: DOCK, find: KEYFRAMES_A, put: KEYFRAMES_A.replace(RING, "box-shadow: inset 0 0 0 2px var(--bar);") },
    { name: "in a role the ring is the accent's, not the role's", file: DOCK, find: KEYFRAMES_A, put: KEYFRAMES_A.replace(RING, "box-shadow: inset 0 0 0 2px var(--acc);") },
    { name: "the spoken line has a box: it is drawn", file: DOCK, find: SPOKEN, put: "#sent-said { margin: 0; }" },
    // ---- the pulse ----
    { name: "the animation's end is not listened for: the attribute stays", file: PULSE, find: AT_END, put: "" },
    { name: "the next value is always the first: a send during a pulse starts nothing", file: PULSE, find: NEXT, put: `(last === "a" ? "a" : "a")` },
    {
        name: "the listener takes the pulse down whenever the event names the value that is there",
        file: PULSE,
        find: AT_END + AT_CANCEL,
        put: `    const named = (event) => {\n        if (event.animationName === sentKeyframes(deps.on.getAttribute(SENT_ATTR) ?? "")) down();\n    };\n    deps.on.addEventListener("animationend", named);\n    deps.on.addEventListener("animationcancel", named);\n`,
    },
    { name: "a count is put beside the name at each send", file: PULSE, find: SET, put: `${SET}            deps.on.append(Object.assign(document.createElement("i"), { textContent: "1" }));\n` },
    { name: "a send is written into the button's accessible name", file: PULSE, find: SET, put: `${SET}            deps.on.setAttribute("aria-label", SENT_WORDS);\n` },
    { name: "the spoken line is never given its words", file: PULSE, find: SAY, put: "" },
    { name: "the spoken line is never emptied", file: PULSE, find: DOWN, put: DOWN.replace(`        deps.say("");\n`, "") },
    { name: "the spoken line is set for a background send too: it is said twice", file: PULSE, find: SAY, put: SAY.replace("if (!background) ", "") },
    // ---- the listener ----
    { name: "a background send starts no pulse", file: HEARD, find: PASSED, put: PASSED.replace("if (heard)", "if (heard && !heard.background)") },
    // ---- the dummy-hooks page's own ----
    { name: "an error is thrown whenever the state is drawn", file: MOCK, find: STATE, put: `${STATE}    queueMicrotask(() => {\n        throw new Error("planted");\n    });\n` },
];

await faultRun({ faults: FAULTS, walk: "sent-pulse-mock.mjs", me: "sent-pulse-faults.mjs", scratchName: "sent-pulse-faults" });
