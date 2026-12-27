// A WINDOW WITH A SECRET ON ITS PAGE (./secret-on-page.mjs), HELD WITHOUT A BROWSER: what takes a picture and what
// reads a page's text are stand-ins here that write down that they were CALLED. Of a window a secret is on, neither
// may be called: a picture that was taken is on disk whatever is done with its name afterwards.
//
// EVERY LINE HERE WAS SEEN RED with the condition it holds taken out of the module (which one is said at the line).
//
// NOT HELD HERE (it needs a browser and a chain, and sign-in-flow.mjs walks it): that the walk marks the window
// before the key is on its page, and reads that the page holds it no more before it takes the mark off.
//
//       node e2e/secret-on-page.selftest.mjs
import { NO_PICTURE, NO_TEXT, secretPages } from "./secret-on-page.mjs";

let passed = 0;
let failed = 0;
/** One line: what was found is what is held, written out. */
const hold = (name, found, wanted) => {
    if (JSON.stringify(found) === JSON.stringify(wanted)) {
        passed += 1;
        console.log(`ok   ${name}`);
    } else {
        failed += 1;
        console.log(`FAIL ${name} — found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
    }
};
/** What is recorded of `window` by `pages`: what each of the two gave, and whether its stand-in was called. */
const recorded = async (pages, window) => {
    const called = [];
    const picture = await pages.picture(window, async () => {
        called.push("picture");
        return "a-file.png";
    });
    const text = await pages.text(window, async () => {
        called.push("text");
        return "what the page shows";
    });
    return { picture, text, called };
};
const AS_EVER = { picture: "a-file.png", text: "what the page shows", called: ["picture", "text"] };
const NOTHING_OF_IT = { picture: NO_PICTURE, text: NO_TEXT, called: [] };

const [first, second] = [{ label: "K" }, { label: "L" }];
const pages = secretPages();
// (Red with every window taken for one a secret is on.)
hold("a window nothing was said of: its picture is taken and its text read, and both are given", await recorded(pages, first), AS_EVER);
pages.on(first);
// (Red with `picture` taking the picture whatever is marked, and with `text` reading whatever is marked: each at its own part.)
hold("A WINDOW A SECRET IS ON: the picture is NOT TAKEN and the text is NOT READ; fixed words stand for each", await recorded(pages, first), NOTHING_OF_IT);
// (Red with one mark for every window in place of the windows marked.)
hold("ANOTHER WINDOW meanwhile is recorded as ever", await recorded(pages, second), AS_EVER);
// (Red with a mark that comes off once the text was refused: the second asking found the window unmarked.)
hold("asked again of the window the secret is on: still nothing of it", await recorded(pages, first), NOTHING_OF_IT);
pages.on(second);
pages.off(second);
// (Red with `off` taking every mark off.)
hold("the mark taken off ANOTHER window leaves this one's: still nothing of it", await recorded(pages, first), NOTHING_OF_IT);
pages.off(first);
// (Red with `off` doing nothing.)
hold("THE MARK TAKEN OFF: the window is recorded as ever again", await recorded(pages, first), AS_EVER);
// (Red with the marks kept by all walks together, outside `secretPages`.)
const other = secretPages();
pages.on(first);
hold("the marks are one walk's: another's list knows nothing of this window's", await recorded(other, first), AS_EVER);

console.log(failed ? `\n${failed} RED, ${passed} ok` : `\nall ok (${passed} lines)`);
process.exit(failed ? 1 : 0);
