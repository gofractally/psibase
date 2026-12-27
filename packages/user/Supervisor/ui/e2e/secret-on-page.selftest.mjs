// A WINDOW WITH A SECRET ON ITS PAGE, AND WHAT THE WALK'S PROCESS WRITES (./secret-on-page.mjs), HELD WITHOUT A
// BROWSER. What takes a picture and what reads a page's text are stand-ins here that write down that they were
// CALLED: of a window a secret is on, neither may be called (a picture that was taken is on disk whatever is done with
// its name afterwards). And a stream's `write` and the process are stand-ins that write down WHAT THEY WERE GIVEN: of a
// key the walk has read, no write may be given it, or a piece of it.
//
// EVERY LINE HERE WAS SEEN RED with the condition it holds taken out of the module (which one is said at the line).
//
// NOT HELD HERE (it needs a browser and a chain, and sign-in-flow.mjs walks it): that the walk marks the window
// before the key is on its page, reads that the page holds it no more before it takes the mark off, and says the key
// as soon as it has read it. Nor that the library's failed step prints the end of a window's log by `log`, with marks
// that are told of the keys the walk has said (signin-lib.mjs, one line each: that file starts a browser as it is
// loaded). Nor that the runtime hands an error nobody caught to the process's own listener and prints nothing of it
// then: that is the runtime's, and was looked at once by hand.
//
//       node e2e/secret-on-page.selftest.mjs
import { NO_KEY, NO_LOG, NO_PICTURE, NO_TEXT, PIECE, holdsKey, secretLines, secretPages, someHoldsKey } from "./secret-on-page.mjs";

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
/** What is recorded of `window` by `pages`: what each of the three gave (the picture, the text, the end of the log), and whether its stand-in was called. */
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
    const log = pages.log(window, () => {
        called.push("log");
        return ["the end of the window's log"];
    });
    return { picture, text, log, called };
};
const AS_EVER = { picture: "a-file.png", text: "what the page shows", log: ["the end of the window's log"], called: ["picture", "text", "log"] };
const NOTHING_OF_IT = { picture: NO_PICTURE, text: NO_TEXT, log: [NO_LOG], called: [] };

// (A list of marks that is told nothing of the keys a walk has said: for it NO KEY WAS SAID. What a key said changes is further down.)
const [first, second] = [{ label: "K" }, { label: "L" }];
const pages = secretPages();
// (Red with every window taken for one a secret is on. Red at the log's part with the end of a log printed only once a key was said, marked or not.)
hold("a window nothing was said of: its picture is taken, its text read and the end of its log read, and each is given", await recorded(pages, first), AS_EVER);
pages.on(first);
// (Red with `picture` taking the picture whatever is marked, with `text` reading whatever is marked, and with `log` reading whatever is marked: each
// at its own part. Red at the log's part too with a list that is told nothing of keys taken for one of a walk that has said a key.)
hold("A WINDOW A SECRET IS ON: the picture is NOT TAKEN, the text is NOT READ and the end of the log is NOT READ; fixed words stand for each", await recorded(pages, first), NOTHING_OF_IT);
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

// ------------------------------------------------------------------ what the walk's process writes
//
// (Two texts of a key's length, made up here by counting through an alphabet: neither is a key of anything.)
const LETTERS = "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ123456789";
const madeUp = (first, pace) => first + Array.from({ length: 51 }, (_, i) => LETTERS[(i * pace + 3) % LETTERS.length]).join("");
const KEY = madeUp("K", 7);
const KEY_2 = madeUp("L", 11);
/** A stream's `write`, standing in: what it was given, each time, and what it answers. */
const writer = (answers = true) => {
    const given = [];
    return {
        given,
        write: (...all) => {
            given.push(all);
            // (A stream calls back once the piece is out: so does this.)
            for (const one of all) if (typeof one === "function") one();
            return answers;
        },
    };
};
/** What `lines.through` hands a stand-in for `chunk`. */
const written = (lines, chunk) => {
    const out = writer();
    lines.through(out.write)(chunk);
    return out.given[0][0];
};
/** A process, standing in: its two streams, what was asked of its uncaught errors, and whether it was ended. */
const standIn = () => {
    const out = writer();
    const err = writer();
    const asked = [];
    const ended = [];
    return { out, err, asked, ended, proc: { stdout: { write: out.write }, stderr: { write: err.write }, on: (name, listener) => void asked.push({ name, listener }), exit: (status) => void ended.push(status) } };
};

{
    const lines = secretLines();
    const out = writer("the stream's own answer");
    const bytes = Buffer.from(`bytes that hold ${KEY}`);
    const callback = () => {};
    const answers = [lines.through(out.write)(`a line that holds ${KEY}\n`, "utf8", callback), lines.through(out.write)(bytes, callback)];
    // (Red with every write cleaned and made anew whatever was said: the bytes are then another object. Red with what follows the
    // piece left out: the encoding and the callback are gone. Red with the stream's answer not given back.)
    hold(
        "WITH NO KEY SAID a write is handed on exactly as it came: the same text, the same bytes, what followed them, and the stream's answer comes back",
        { text: out.given[0][0], sameBytes: out.given[1][0] === bytes, followed: [out.given[0][1], out.given[0][2] === callback, out.given[1][1] === callback], answers },
        { text: `a line that holds ${KEY}\n`, sameBytes: true, followed: ["utf8", true, true], answers: ["the stream's own answer", "the stream's own answer"] },
    );
}
{
    const lines = secretLines();
    lines.say(KEY);
    // (Red with the first place alone taken out of a text.)
    hold("A KEY THAT WAS SAID is in nothing that is written: fixed words stand at each place it stood, in one line and in the next", written(lines, `typed ${KEY} and again ${KEY}\nand ${KEY} once more\n`), `typed ${NO_KEY} and again ${NO_KEY}\nand ${NO_KEY} once more\n`);
    const bytes = Buffer.from("bytes with nothing of it");
    const out = written(lines, Buffer.from(`[console.log] the key is ${KEY}`));
    // (Red with bytes handed on as they came whatever they hold. Red at the last part, and at the line of no key said, with bytes that hold nothing made anew.)
    hold(
        "BYTES ALIKE: bytes that hold the key are written as bytes without it, and bytes that hold nothing of it are the same bytes",
        { bytes: out instanceof Uint8Array, says: Buffer.from(out).toString("utf8"), same: written(lines, bytes) === bytes },
        { bytes: true, says: `[console.log] the key is ${NO_KEY}`, same: true },
    );
    // (Red with the whole key alone looked for: a window's log keeps the first 300 characters of a line, and the key is cut there.)
    hold(
        `A PIECE OF THE KEY of ${PIECE} characters or more is taken out as the key is: its beginning (a log's line cut in the key), its end, its middle`,
        [written(lines, `cut here: ${KEY.slice(0, PIECE)}`), written(lines, `${KEY.slice(-PIECE - 3)} is its end`), written(lines, `<${KEY.slice(10, 40)}>`)],
        [`cut here: ${NO_KEY}`, `${NO_KEY} is its end`, `<${NO_KEY}>`],
    );
    // (Red with a piece one character shorter taken out where a text that holds the key is gone through. A text that holds such a piece and no more is `holdsKey`'s to say, at its own line.)
    hold(
        `a piece of fewer than ${PIECE} characters is not the key: beside the key itself it stays, and ordinary text is not eaten`,
        written(lines, `${KEY} and only ${KEY.slice(20, 20 + PIECE - 1)} of it`),
        `${NO_KEY} and only ${KEY.slice(20, 20 + PIECE - 1)} of it`,
    );
    lines.say(KEY_2);
    // (Red with the key said last alone remembered.)
    hold("A SECOND KEY SAID: neither is written", written(lines, `${KEY} and ${KEY_2}`), `${NO_KEY} and ${NO_KEY}`);
    // (Red with the keys kept by all walks together, outside `secretLines`.)
    hold("the keys are one walk's: another's knows nothing of them", written(secretLines(), `as it came: ${KEY}`), `as it came: ${KEY}`);
}
{
    const lines = secretLines();
    const refused = [];
    for (const no of ["short", "", 52]) {
        try {
            lines.say(no);
            refused.push("taken");
        } catch (e) {
            refused.push(String(e.message));
        }
    }
    const words = `a key the walk says it has read is a text of ${PIECE} characters or more`;
    // (Red with anything at all taken for a key: a text shorter than a piece is never found, and the walk would be told it is kept out.)
    hold("WHAT CANNOT BE KEPT OUT IS NOT TAKEN FOR A KEY: a short text, an empty one, a number are each refused in fixed words", refused, [words, words, words]);
}
// (`holdsKey`, which the walk asks of a window's log. Red at the first two parts with the whole key alone looked for; red at the second with the
// key's last piece not looked for; red at the third with a piece one character shorter taken for it.)
hold(
    "WHETHER A TEXT HOLDS THE KEY (`holdsKey`): a piece of it of PIECE characters, yes; its last PIECE characters, yes; one character fewer, no",
    [holdsKey(`cut: ${KEY.slice(20, 20 + PIECE)}`, KEY), holdsKey(`its end: ${KEY.slice(-PIECE)}`, KEY), holdsKey(`cut: ${KEY.slice(20, 20 + PIECE - 1)}`, KEY)],
    [true, true, false],
);
// (`someHoldsKey`, of a window's log. Red at the first part with the first line alone looked at, and with every line asked to hold it; red at the
// last with a log of no lines taken for one that holds it.)
hold(
    "WHETHER A LOG HOLDS THE KEY (`someHoldsKey`): one line among others that holds a piece of it, yes; lines that hold nothing of it, no; no lines, no",
    [someHoldsKey(["[http 404] GET an address", `[console.log] cut: ${KEY.slice(5, 5 + PIECE)}`, "[pageerror] a word"], KEY), someHoldsKey(["[http 404] GET an address", "[pageerror] a word"], KEY), someHoldsKey([], KEY)],
    [true, false, false],
);
{
    const { out, err, asked, ended, proc } = standIn();
    const lines = secretLines();
    lines.guard(proc);
    proc.stdout.write(`before any key: ${KEY}\n`);
    // (Red with the process's uncaught errors taken as soon as it is guarded.)
    hold("THE PROCESS, GUARDED, NO KEY SAID: what it writes is written as it came, and nothing is asked of its uncaught errors", { wrote: out.given.map((all) => all[0]), asked: asked.length }, { wrote: [`before any key: ${KEY}\n`], asked: 0 });
    lines.say(KEY);
    proc.stdout.write(`on the one stream: ${KEY}\n`);
    proc.stderr.write(`on the other: ${KEY}\n`);
    // (Red at the second part with one stream alone guarded.)
    hold("A KEY SAID: BOTH of the process's streams write without it", { out: out.given[1][0], err: err.given[0][0] }, { out: `on the one stream: ${NO_KEY}\n`, err: `on the other: ${NO_KEY}\n` });
    lines.say(KEY_2);
    // (Red with the errors taken again at every key said.)
    hold("and its uncaught errors are taken from the first key on, ONCE, however many keys are said", asked.map((one) => one.name), ["uncaughtException"]);
    const wroteBefore = err.given.length;
    asked[0]?.listener(Object.assign(new Error(`could not type ${KEY}`), { stack: `Error: could not type ${KEY}\n    at a place` }));
    // (Red at the first part with the error written past the guarded stream. Red at the second with the process left running.)
    hold(
        "AN ERROR NOBODY CAUGHT that holds the key: what it says goes to the process's error stream without the key, and the process is then ended with status 1",
        { wrote: err.given.slice(wroteBefore).map((all) => all[0]), ended },
        { wrote: [`Error: could not type ${NO_KEY}\n    at a place\n`], ended: [1] },
    );
}
{
    const { asked, proc } = standIn();
    const lines = secretLines();
    lines.say(KEY);
    lines.guard(proc);
    // (Red with the errors taken only where a key is said after the guard.)
    hold("a key said BEFORE the process was guarded: its uncaught errors are taken as it is guarded", asked.map((one) => one.name), ["uncaughtException"]);
}

// ------------------------------------------------------------------ the end of a marked window's log
//
// A page can write a key to its console BEFORE THE WALK HAS READ IT (the key is shown, the walk reads it a moment
// later): a failed step that printed the end of that window's log then would print a key nothing can keep out, since
// the one place knows only the keys that were said. So of a marked window the end of the log is read only once the
// walk has said a key; until then fixed words stand in its place. The list of marks is told by the walk's own keys
// (`secretLines().said`).
{
    const lines = secretLines();
    const marks = secretPages(lines.said);
    /** What `marks` gives for the end of `window`'s log, where the log ends in `ends`; and how often what reads the log was called. */
    const endOf = (window, ends) => {
        let called = 0;
        const log = marks.log(window, () => {
            called += 1;
            return ends;
        });
        return { log, called };
    };
    const ENDS = ["[console.log] an ordinary line", `[console.log] the key is ${KEY}`];
    // (Another walk has said a key, the same one: nothing of this walk's.)
    secretLines().say(KEY);
    marks.on(first);
    // (Red with a marked window's log read whatever was said. Red with every walk taken for one that has said a key. Red with the keys kept by all
    // walks together.)
    hold(
        "A WINDOW A SECRET IS ON, AND THE WALK HAS SAID NO KEY (another walk's key is not this walk's): the end of its log is NOT READ, and fixed words stand for it",
        endOf(first, ENDS),
        { log: [NO_LOG], called: 0 },
    );
    // (Red with the end of a log printed only once a key was said, marked or not.)
    hold("ANOTHER WINDOW meanwhile, not marked, the walk having said no key: the end of its log is read and given as it is", endOf(second, ENDS), { log: ENDS, called: 1 });
    lines.say(KEY);
    const once = endOf(first, ENDS);
    // (Red with a marked window's log refused whatever was said. Red with no walk ever taken for one that has said a key.)
    hold(
        "THE SAME WINDOW ONCE THE WALK HAS SAID A KEY: the end of its log is read, and written through the one place its lines hold no key",
        { called: once.called, wrote: once.log.map((line) => written(lines, line)) },
        { called: 1, wrote: ["[console.log] an ordinary line", `[console.log] the key is ${NO_KEY}`] },
    );
    // (Red with a key said taken for a reason to take the picture or read the text of a marked window.)
    hold(
        "AND A KEY SAID TAKES NO MARK OFF: of that window still no picture is taken and its text is not read",
        await recorded(marks, first),
        { picture: NO_PICTURE, text: NO_TEXT, log: ["the end of the window's log"], called: ["log"] },
    );
    marks.off(first);
    // (Red with `off` doing nothing. Red at the log's part with the end of a log refused where a key was said and the window is NOT marked.)
    hold("THE MARK TAKEN OFF, A KEY SAID: the window is recorded as ever, the end of its log too", await recorded(marks, first), AS_EVER);
}

console.log(failed ? `\n${failed} RED, ${passed} ok` : `\nall ok (${passed} lines)`);
process.exit(failed ? 1 : 0);
