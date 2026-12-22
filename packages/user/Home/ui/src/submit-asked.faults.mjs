// Plants faults, one at a time, in what the dock answers the supervisor's frame when it asks whether a role is in use
// (submit-asked.ts), and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/submit-asked.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// THE FIRST FAULTS ARE THE DOCK AS IT WAS: an app that has no frame under the dock is answered nothing (the frame waited
// its three seconds, and then signed as the person what a plugin made with no role told); then answered only while
// nothing is held and no role is in use; then a window that may not ask is answered nothing (the frame now signs
// nothing where it is not answered: the person's send fails after three seconds, and the dock gave no reason).
import { plant } from "./test/planted.mjs";

const BACK = "source.postMessage({ type: ROLES_SUBMIT_REPLY, id, ...more }, event.origin);";
const HEARD = "if (!m || m.type !== ROLES_SUBMIT || typeof m.id !== \"string\" || event.origin !== at.supervisor() || !event.source) return undefined;";
const WHOSE = "if (parent !== at.page && (!slot || parent !== slot)) {";
const STRAY = `${WHOSE}\n        refuse(NOT_OPENED_HERE);\n        return undefined;\n    }`;
const REFUSE = "const refuse = (words: string) => back({ role: true, done: true, ok: false, words });";
const HELD = "if (held) {\n        refuse(held);\n        return undefined;\n    }";
const NO_ROLE = "if (acting === null) {\n        back({ role: false });\n        return undefined;\n    }";
const NO_FRAME = "if (!slot) {\n        refuse(notAsYourself(acting));\n        return undefined;\n    }";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the dock as it was ----
    ["an app that has no frame is answered nothing (the dock as it first was: the frame waits three seconds)", STRAY, "if (!slot || (parent !== at.page && parent !== slot)) return undefined;"],
    ["WHILE A SEND IS HELD an app that has no frame is answered nothing (the dock as it was: signed as the person after three seconds)", HELD, "if (held) {\n        if (slot) refuse(held);\n        return undefined;\n    }"],
    ["WHILE A ROLE IS IN USE an app that has no frame is answered nothing (the dock as it was)", NO_FRAME, "if (!slot) return undefined;"],
    ["A WINDOW THAT MAY NOT ASK is answered nothing (the dock as it was)", STRAY, "if (parent !== at.page && (!slot || parent !== slot)) return undefined;"],
    // ---- a window that may not ask ----
    ["a window that may not ask is answered \"no role\": the frame under it signs as the person", STRAY, STRAY.replace("refuse(NOT_OPENED_HERE);", "back({ role: false });")],
    ["a window that may not ask is refused, and its question goes on all the same", STRAY, STRAY.replace("\n        return undefined;", "")],
    ["a window that may not ask is refused without words", STRAY, STRAY.replace("refuse(NOT_OPENED_HERE);", 'refuse("");')],
    ["a window that may not ask is refused in other words", 'export const NOT_OPENED_HERE = "Nothing was sent: this page was not opened by Home";', 'export const NOT_OPENED_HERE = "Nothing was sent";'],
    ["a window that may not ask is told what holds a send", STRAY, STRAY.replace("refuse(NOT_OPENED_HERE);", "refuse(at.held() ?? NOT_OPENED_HERE);")],
    ["a window that may not ask is told who the person acts as", STRAY, STRAY.replace("refuse(NOT_OPENED_HERE);", "refuse(at.acting() === null ? NOT_OPENED_HERE : notAsYourself(at.acting() ?? \"\"));")],
    // ---- an app that has no frame ----
    ["while a send is held an app that has no frame is answered \"no role\": signed as the person at once", HELD, "if (held) {\n        if (slot) refuse(held);\n        else back({ role: false });\n        return undefined;\n    }"],
    ["while a send is held AND a role is in use, an app that has no frame is refused in the role's words, not the hold's", HELD, "if (held && (slot || at.acting() === null)) {\n        refuse(held);\n        return undefined;\n    }"],
    ["while a role is in use an app that has no frame is answered \"no role\"", NO_FRAME, "if (!slot) {\n        back({ role: false });\n        return undefined;\n    }"],
    ["while a role is in use the question of an app that has no frame is handed on to the stack", NO_FRAME, ""],
    ["while a role is in use an app that has no frame is refused without words", NO_FRAME, NO_FRAME.replace("refuse(notAsYourself(acting))", 'refuse("")')],
    ["the refusal while a role is in use does not name the account acted as", "you are acting as ${name}, and", "you are acting as another account, and"],
    ["any window of the supervisor's origin is answered for an app that has no frame, as the dock's own frame is", STRAY, STRAY.replace(WHOSE, "if (slot && parent !== at.page && parent !== slot) {")],
    ["a name that is no app's is answered for", "if (!at.isApp(m.app)) return undefined;", ""],
    // ---- a refusal ----
    ["a refusal is answered after the call that heard it, not in it", REFUSE, "const refuse = (words: string) => void setTimeout(() => back({ role: true, done: true, ok: false, words }), 0);"],
    ["a refusal is not said to be the end: the frame waits for one", REFUSE, REFUSE.replace("done: true, ", "")],
    ["a refusal is answered as sent", REFUSE, REFUSE.replace("ok: false, words", 'ok: true, result: "sent", words')],
    ["a refusal says that no role is in use", REFUSE, REFUSE.replace("role: true", "role: false")],
    ["a refusal has lost its words", REFUSE, REFUSE.replace("ok: false, words }", 'ok: false, words: "" }')],
    // ---- the answer, and who is heard ----
    ["the answer is posted at any origin", BACK, BACK.replace("event.origin", '"*"')],
    ["the answer has no number of the question", BACK, BACK.replace("id, ...more", 'id: "", ...more')],
    ["the answer is sent as the question, not as its reply", BACK, BACK.replace("type: ROLES_SUBMIT_REPLY", "type: ROLES_SUBMIT")],
    ["a message of any origin is heard", HEARD, HEARD.replace(" || event.origin !== at.supervisor()", "")],
    ["a message with no window to answer is heard", HEARD, HEARD.replace(" || !event.source", "")],
    ["a question without its number is heard", HEARD, HEARD.replace(' || typeof m.id !== "string"', "")],
    ["any message of the supervisor's is taken for the question", HEARD, HEARD.replace(" || m.type !== ROLES_SUBMIT", "")],
    // ---- an app that has a frame, and no role ----
    ["for an app that has a frame any window of the supervisor's origin is answered, as its own frame is", STRAY, STRAY.replace(WHOSE, "if (!slot && parent !== at.page) {")],
    ["the frame of an app's page is refused for its own app", STRAY, STRAY.replace(WHOSE, "if (parent !== at.page) {")],
    ["the dock's own frame is not heard for an app that has a frame", STRAY, `${STRAY}\n    if (slot && parent !== slot) return undefined;`],
    ["a send that is held is not refused: the stack is asked", "if (held) {", "if (held && false) {"],
    ["with no role in use nobody is answered", NO_ROLE, "if (acting === null) return undefined;"],
    ["with no role in use the answer comes after the call that heard it, not in it", NO_ROLE, NO_ROLE.replace("back({ role: false });", "setTimeout(() => back({ role: false }), 0);")],
    ["with no role in use the answer is that one is", NO_ROLE, NO_ROLE.replace("role: false", "role: true")],
    ["with a role in use an app that has a frame is answered no role", NO_ROLE, NO_ROLE.replace("if (acting === null) {", "if (acting === null || slot) {")],
    ["the question handed on has lost its actions", "actions: m.actions, back };", "back };"],
    ["the question handed on names no app", "return { id, app, user: m.user,", 'return { id, app: "", user: m.user,'],
    ["the question handed on has lost the account the plugin was told", "as: m.as, actions:", "actions:"],
];

plant("submit-asked", [{ name: "submit-asked", model: "submit-asked.ts", tests: "submit-asked.test.ts", faults: FAULTS }], process.argv[2]);
