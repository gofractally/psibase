// Plants faults, one at a time, in how the dock has the stack in use confirmed again and what it tells a send whose
// re-check failed (recheck.ts), and says which tests each turns red (test/planted.mjs has the way).
//
//   node src/recheck.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// THE FIRST FAULTS ARE THE PAGE AS IT WAS: an asking that failed was kept as the one under way, and a send whose
// re-check failed was told nothing (the supervisor's frame held its page's call for ten minutes).
import { plant } from "./test/planted.mjs";

const OVER = "            .finally(over)\n";
const MINE = "if (under === mine) under = undefined;";
const AFTER = ".then(() => one.after())";
const SAID = "                at.failed(why);\n";
const LATER = "if (at.inRole() && !at.confirmed() && !under) at.later(atLeast);";
const THROWN = "                throw why;\n";
const ASKED = "new Promise<void>((asked) => asked(one.ask()))";
const WAITING = "if (at.inRole() && !at.confirmed() && at.unread() && atLeast !== undefined) return now(atLeast);";
const NOT_NOW = "if (!at.inRole() || !at.confirmed()) return under ?? Promise.resolve();";
const ASK = "        return now(atLeast);\n    };\n    /**\n     * THE STACK IN USE IS CONFIRMED AGAIN";
const NEXT = "const next = () => (under && under !== waited ? recheck(atLeast) : decide(atLeast));";
const FOLLOW = "return waited.then(next, next);";
const END = "const end = (words: string) => at.back({ role: true, done: true, ok: false, words });";
const FAILED = "    } catch {\n        return end(NOT_CONFIRMED);\n    }";
const STOPPED = "if (stopped) return end(stopped);";
const GO = "    at.go();\n};";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the page as it was ----
    ["THE PAGE AS IT WAS: an asking that failed is kept as the asking under way", OVER, "            .then(() => over())\n"],
    ["THE PAGE AS IT WAS: a re-check that failed is the sender's own failure, and the frame is never answered", FAILED, "    } catch (why) {\n        throw why;\n    }"],
    // ---- an asking that failed ----
    ["an asking is never done with, however it ended", OVER, ""],
    ["the failure is swallowed: whoever waited on the asking is told it ended well", THROWN, ""],
    ["a failed asking is not said", SAID, ""],
    ["LEFT NOT CONFIRMED, and never asked again", LATER, ""],
    ["asked again by itself although the stack is confirmed", LATER, LATER.replace("at.inRole() && !at.confirmed() && !under", "at.inRole() && !under")],
    ["asked again by itself although no role is in use", LATER, LATER.replace("at.inRole() && !at.confirmed()", "!at.confirmed()")],
    ["asked again by itself although a newer asking is under way", LATER, LATER.replace(" && !under", "")],
    ["asked again by itself at no block, although an event asked", LATER, LATER.replace("at.later(atLeast)", "at.later()")],
    ["an older asking that ends puts an end to the newer one's being under way", MINE, "under = undefined;"],
    ["what the page does after an asking is done although the asking failed", AFTER, ".then(() => one.after(), () => one.after())"],
    ["a throw in what the page does after an asking is nobody's failure", AFTER, ".then(() => {\n                try {\n                    one.after();\n                } catch {\n                    /* lost */\n                }\n            })"],
    ["an asking that throws as it is made throws at whoever asked", ASKED, "one.ask()"],
    // ---- which asking is under way ----
    ["what the page does after an asking is not done", AFTER, ".then(() => undefined)"],
    ["nobody is signed in, and the frame is asked all the same", "if (!one) return Promise.resolve();", ""],
    ["the frame is asked at no block, although an event asked", "const one = at.begin(atLeast);", "const one = at.begin();"],
    ["a second send meanwhile asks again", NOT_NOW, "if (!at.inRole()) return Promise.resolve();"],
    ["a send meanwhile does not wait for the asking under way", NOT_NOW, "if (!at.inRole() || !at.confirmed()) return Promise.resolve();"],
    ["the frame is asked where nobody acts as an account", NOT_NOW, "if (!at.confirmed()) return under ?? Promise.resolve();"],
    ["a send whose stack is confirmed asks nothing", ASK, ASK.replace("return now(atLeast);", "return Promise.resolve();")],
    ["an event whose stack is confirmed is asked for at no block", ASK, ASK.replace("return now(atLeast);", "return now();")],
    ["an event asks where nobody acts as an account, because a stack waited to be asked again", WAITING, WAITING.replace("at.inRole() && ", "")],
    ["a send asks while the stack waits to be asked again", WAITING, WAITING.replace(" && atLeast !== undefined", "")],
    ["an event while the stack waits to be asked again is not asked for", WAITING, ""],
    ["an event while the stack waits to be asked again is asked for at no block", WAITING, WAITING.replace("return now(atLeast);", "return now();")],
    ["an event asks beside an asking the page makes by another road", WAITING, WAITING.replace(" && at.unread()", "")],
    ["an event does not wait for the asking under way: it is asked for beside it", FOLLOW, "return now(atLeast);"],
    ["an event that waited on an asking that FAILED is never asked for", FOLLOW, "return waited.then(next);"],
    ["two events that waited on one asking are asked for at once", NEXT, "const next = () => now(atLeast);"],
    ["an event behind a newer asking joins it, and is never asked for", NEXT, "const next = () => decide(atLeast);"],
    // ---- a send, from its re-check on ----
    ["the failure is swallowed, and the frame is never answered", FAILED, "    } catch {\n        return;\n    }"],
    ["after a re-check that failed the send goes on all the same", FAILED, "    } catch {\n        stopped = null;\n    }"],
    ["a re-check that failed is answered twice", FAILED, FAILED.replace("return end(NOT_CONFIRMED);", "end(NOT_CONFIRMED);\n        return end(NOT_CONFIRMED);")],
    ["the failure's words are others", 'export const NOT_CONFIRMED = "The account you act as could not be confirmed: nothing was sent, try again";', 'export const NOT_CONFIRMED = "Nothing was sent";'],
    ["a send that is ended is answered ok: true", END, END.replace("ok: false", "ok: true")],
    ["the words of the end are lost", END, END.replace("words });", 'words: "" });')],
    ["an end is not said to be the end: the frame waits on", END, END.replace("done: true, ", "")],
    ["an end says that no role is in use", END, END.replace("role: true", "role: false")],
    ["the send does not wait for its re-check", "await at.recheck();", "at.recheck().catch(() => undefined);"],
    ["what stops the send is read before its re-check", "        await at.recheck();\n        stopped = at.stopped();", "        stopped = at.stopped();\n        await at.recheck();"],
    ["a send that is stopped is handed on all the same", STOPPED, "if (stopped) end(stopped);"],
    ["a send that is stopped is not told so", STOPPED, "if (stopped) return;"],
    ["a send is handed on twice", GO, "    at.go();\n    at.go();\n};"],
    ["a send is never handed on", GO, "};"],
];

plant("recheck", [{ name: "recheck", model: "recheck.ts", tests: "recheck.test.ts", faults: FAULTS }], process.argv[2]);
