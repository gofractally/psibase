// Plants faults, one at a time, in what the dock answers the supervisor's frame when it asks whether a role is in use
// (submit-asked.ts), and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/submit-asked.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// THE FIRST FAULT IS THE DOCK AS IT WAS: an app that has no frame under the dock is answered nothing, and the frame
// waits its three seconds before it signs.
import { plant } from "./test/planted.mjs";

const AT_ONCE = "if (parent === at.page && at.held() === null && !at.inRole()) back({ role: false });";
const BACK = "source.postMessage({ type: ROLES_SUBMIT_REPLY, id, ...more }, event.origin);";
const HEARD = "if (!m || m.type !== ROLES_SUBMIT || typeof m.id !== \"string\" || event.origin !== at.supervisor() || !event.source) return undefined;";
const WHOSE = "if (parent !== at.page && parent !== slot) return undefined;";
const NO_ROLE = "if (!at.inRole()) {\n        back({ role: false });";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    ["an app that has no frame is answered nothing (the dock as it was: the frame waits three seconds)", AT_ONCE, ""],
    ["an app that has no frame is answered after the call that heard it, not in it", AT_ONCE, AT_ONCE.replace("back({ role: false });", "setTimeout(() => back({ role: false }), 0);")],
    ["an app that has no frame is answered that a role is in use", AT_ONCE, AT_ONCE.replace("role: false", "role: true")],
    ["an app that has no frame is answered at once while a role is in use", AT_ONCE, AT_ONCE.replace(" && !at.inRole()", "")],
    ["an app that has no frame is answered at once while a send is held", AT_ONCE, AT_ONCE.replace(" && at.held() === null", "")],
    ["any window of the supervisor's origin is answered for an app that has no frame", AT_ONCE, AT_ONCE.replace("parent === at.page && ", "")],
    ["a name that is no app's is answered for", "if (!at.isApp(m.app)) return undefined;", ""],
    ["the answer is posted at any origin", BACK, BACK.replace("event.origin", '"*"')],
    ["the answer has no number of the question", BACK, BACK.replace("id, ...more", 'id: "", ...more')],
    ["the answer is sent as the question, not as its reply", BACK, BACK.replace("type: ROLES_SUBMIT_REPLY", "type: ROLES_SUBMIT")],
    ["a message of any origin is heard", HEARD, HEARD.replace(" || event.origin !== at.supervisor()", "")],
    ["a message with no window to answer is heard", HEARD, HEARD.replace(" || !event.source", "")],
    ["a question without its number is heard", HEARD, HEARD.replace(' || typeof m.id !== "string"', "")],
    ["any message of the supervisor's is taken for the question", HEARD, HEARD.replace(" || m.type !== ROLES_SUBMIT", "")],
    ["for an app that has a frame any window of the supervisor's origin is answered", WHOSE, ""],
    ["the frame of an app's page is not heard for its own app", WHOSE, "if (parent !== at.page) return undefined;"],
    ["the dock's own frame is not heard for an app that has a frame", WHOSE, "if (parent !== slot) return undefined;"],
    ["a send that is held is not refused: the stack is asked", "if (held) {", "if (held && false) {"],
    ["a send that is held is refused without the hold's words", "ok: false, words: held });", 'ok: false, words: "" });'],
    ["a send that is held is answered as sent", "done: true, ok: false, words: held", "done: true, ok: true, words: held"],
    ["with no role in use an app that has a frame is answered nothing", NO_ROLE, "if (!at.inRole()) {"],
    ["with a role in use an app that has a frame is answered no role", NO_ROLE, NO_ROLE.replace("if (!at.inRole()) {", "if (at.inRole() || !at.inRole()) {")],
    ["the question handed on has lost its actions", "actions: m.actions, back };", "back };"],
    ["the question handed on names no app", "return { id, app, user: m.user,", 'return { id, app: "", user: m.user,'],
    ["the question handed on has lost the account the plugin was told", "as: m.as, actions:", "actions:"],
];

plant("submit-asked", [{ name: "submit-asked", model: "submit-asked.ts", tests: "submit-asked.test.ts", faults: FAULTS }], process.argv[2]);
