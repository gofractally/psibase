// Plants faults, one at a time, in what the dock answers a legacy page's frame when it asks whether its app is used in
// a role (role-asked.ts), and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/role-asked.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// THE FIRST FAULT IS THE DOCK AS IT WAS: a window that may not ask is answered nothing. (The frame then took no answer
// for "no role" and ran the page's call as the person; now it runs nothing where it is not answered, and the person's
// page fails after three seconds with no reason the dock could give.)
import { plant } from "./test/planted.mjs";

const BACK = "source.postMessage({ type: ROLES_ASK_REPLY, id, ...more }, event.origin);";
const HEARD = "if (!m || m.type !== ROLES_ASK || typeof m.id !== \"string\" || event.origin !== at.supervisor() || !event.source || !at.isApp(m.app)) return;";
const OPENED = "const opened = (!!slot && source.parent === slot) || at.putUp(m.app).includes(source.parent);";
const WHOSE = "if (!opened)";
const STRAY = `${WHOSE} return back({ role: "refused", words: NOT_OPENED });`;
const READ = "const word = at.word(m.app);";
const SAID = 'back({ role: word.role, ...(word.role === "role" ? { as: word.as } : {}) });';

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the dock as it was ----
    ["A WINDOW THAT MAY NOT ASK is answered nothing (the dock as it was)", STRAY, `${WHOSE} return;`],
    // ---- a window that may not ask ----
    ["a window that may not ask is answered \"none\": the page under it runs as the person", STRAY, `${WHOSE} return back({ role: "none" });`],
    ["a window that may not ask is answered \"unknown\": its frame asks again, and again", STRAY, `${WHOSE} return back({ role: "unknown" });`],
    ["a window that may not ask is refused, and is then told what the stack says all the same", STRAY, `${WHOSE} back({ role: "refused", words: NOT_OPENED });`],
    ["a window that may not ask is refused without words", STRAY, `${WHOSE} return back({ role: "refused" });`],
    ["a window that may not ask is refused in other words", 'export const NOT_OPENED = "Nothing was done: this page was not opened by Home";', 'export const NOT_OPENED = "Nothing was done";'],
    ["the stack is read for a window that may not ask, before it is refused", `${STRAY}\n    ${READ}`, `${READ}\n    ${STRAY}`],
    ["for an app that has a frame any window of the supervisor's origin is answered, as its own frame is", OPENED, OPENED.replace("(!!slot && source.parent === slot)", "!!slot")],
    ["an app that has no frame under the dock is answered what the stack says", OPENED, OPENED.replace("(!!slot && source.parent === slot)", "!slot || source.parent === slot")],
    ["the frame of an app's page is refused for its own app", OPENED, OPENED.replace("(!!slot && source.parent === slot)", "(!!slot && source.parent !== slot && false)")],
    // ---- a page the dock put up in its own window ----
    ["THE FRAME OF A PAGE THE DOCK PUT UP IN ITS OWN WINDOW IS REFUSED (the branch as it was: a layer's page reads nothing)", OPENED, OPENED.replace(" || at.putUp(m.app).includes(source.parent)", "")],
    ["while a page of the app's is up in the dock's window, any window that names the app is answered", OPENED, OPENED.replace("at.putUp(m.app).includes(source.parent)", "at.putUp(m.app).length > 0")],
    ["the frame of a page the dock put up is answered for whichever app it names", OPENED, OPENED.replace("at.putUp(m.app)", 'at.putUp("auth-multi")')],
    // ---- the answer ----
    ["the answer is posted at any origin", BACK, BACK.replace("event.origin", '"*"')],
    ["the answer has no number of the question", BACK, BACK.replace("id, ...more", 'id: "", ...more')],
    ["the answer is sent as the question, not as its reply", BACK, BACK.replace("type: ROLES_ASK_REPLY", "type: ROLES_ASK")],
    ["the answer comes after the call that heard it, not in it", SAID, `setTimeout(() => ${SAID.slice(0, -1)}, 0);`],
    ["a role is said without the account", SAID, "back({ role: word.role });"],
    ["a stack that is not confirmed is said as \"none\"", SAID, SAID.replace("role: word.role,", 'role: word.role === "unknown" ? "none" : word.role,')],
    ["a role is said as \"none\"", SAID, 'back({ role: "none" });'],
    ["the stack is read for another app than the one named", READ, 'const word = at.word("");'],
    // ---- who is heard ----
    ["a message of any origin is heard", HEARD, HEARD.replace(" || event.origin !== at.supervisor()", "")],
    ["a message with no window to answer is heard", HEARD, HEARD.replace(" || !event.source", "")],
    ["a question without its number is heard", HEARD, HEARD.replace(' || typeof m.id !== "string"', "")],
    ["any message of the supervisor's is taken for the question", HEARD, HEARD.replace(" || m.type !== ROLES_ASK", "")],
    ["a question that names no app is answered", HEARD, HEARD.replace(" || !at.isApp(m.app)", "")],
];

plant("role-asked", [{ name: "role-asked", model: "role-asked.ts", tests: "role-asked.test.ts", faults: FAULTS }], process.argv[2]);
