// A WALK'S HOLD LINES (./hold-lines.mjs), HELD WITHOUT A BROWSER AND WITHOUT A CHAIN: what a line does with what is
// right and with what is wrong, with PLANTS and without; what the walk's end says of the wrong expectations; and the
// count.
//
// I.   WITHOUT PLANTS: a line holds what is right and says nothing; what is wrong fails AT THE LINE, saying both.
// II.  WITH PLANTS=1: what is right is held first; then the line's wrong expectation is compared at the same line and
//      is RED, or NOT RED where it is no other answer than the right one; the end lists them and is well only if at
//      least one was held and every one was red.
// III. THE COUNT: a line that held counts one, with PLANTS and without; the end holds the number against what a
//      whole walk makes, and says both where they differ.
//
// EVERY LINE HERE WAS SEEN RED with the thing it holds taken out of hold-lines.mjs (which one is said at the line).
//
// NOT HELD HERE: that a walk's steps read from the pages what they hand to `hold`, and that a fault of the pages
// would be seen there. That is with the walks, and with the pages' own unit tests.
//
//       node e2e/hold-lines.selftest.mjs
import { holdLines, same } from "./hold-lines.mjs";

let passed = 0;
let failed = 0;
/** One line: `found()` is what the file under test gave, `as(found)` whether that is what the line holds. */
const line = (name, found, as) => {
    let got;
    try {
        got = found();
    } catch (e) {
        got = `(it threw: ${e?.message ?? e})`;
    }
    if (as(got)) {
        passed += 1;
        console.log(`ok   ${name}`);
    } else {
        failed += 1;
        console.log(`FAIL ${name} — it gave ${JSON.stringify(got)}`);
    }
};
/** A walk's lines whose wrong-expectation lines are kept in `said`, not printed. */
const walk = (options) => {
    const said = [];
    return { said, ...holdLines({ ...options, say: (words) => said.push(words) }) };
};
/** What a call threw, in its words; nothing where it did not throw. */
const thrown = (call) => {
    try {
        call();
    } catch (e) {
        return e.message;
    }
    return undefined;
};

// ------------------------------------------------------------------ I: without PLANTS
// (Red with `if (!plants) return;` taken out: the line is then said without PLANTS too.)
line(
    "without PLANTS, what is right is held: nothing is thrown, nothing is said, the line counts one",
    () => {
        const w = walk({ plants: false });
        const threw = thrown(() => w.hold("whose session the host has", "alice1", "alice1", "bob1"));
        return { threw, said: w.said, made: w.made() };
    },
    (got) => same(got, { said: [], made: 1 }),
);
// (Red with the throw taken out: this one and the fourth of II.)
line(
    "without PLANTS, what is wrong fails AT THE LINE, saying of what, what was found and what is held; it does not count",
    () => {
        const w = walk({ plants: false });
        const threw = thrown(() => w.hold("whose session the host has", "bob1", "alice1", "bob1"));
        return { threw, made: w.made() };
    },
    (got) => same(got, { threw: 'whose session the host has: found "bob1", where "alice1" is held', made: 0 }),
);
// (Red with `holds` left out of the first comparison, so that `same` is used whatever the line gives: this one and the third of II.)
line(
    "a comparison of the line's own is the one used: two lists held as sets are the same in another order, which `same` would not take",
    () => {
        const asSets = (found, wanted) => same([...found].sort(), [...wanted].sort());
        const w = walk({ plants: false });
        return { threw: thrown(() => w.hold("the accounts listed", ["b", "a"], ["a", "b"], ["a"], asSets)), made: w.made() };
    },
    (got) => same(got, { made: 1 }),
);
// (Red with `if (!plants) return { lines: "", well: true };` taken out of `wrongEnd`: no line was held, so it is not well.)
line(
    "without PLANTS the walk's end has no wrong-expectation lines, and is well",
    () => {
        const w = walk({ plants: false });
        w.hold("a thing", 1, 1, 2);
        return w.wrongEnd();
    },
    (got) => same(got, { lines: "", well: true }),
);
// (Red with `=== "1"` made any value that is set.)
line(
    "PLANTS is read from the environment where the walk does not say: on for 1, off for nothing, and off for 0",
    () => {
        const before = process.env.PLANTS;
        const read = (value) => {
            if (value === undefined) delete process.env.PLANTS;
            else process.env.PLANTS = value;
            return holdLines().plants;
        };
        const got = { one: read("1"), nothing: read(undefined), zero: read("0") };
        if (before === undefined) delete process.env.PLANTS;
        else process.env.PLANTS = before;
        return got;
    },
    (got) => same(got, { one: true, nothing: false, zero: false }),
);

// ------------------------------------------------------------------ II: with PLANTS=1
// (Red with the comparison against the wrong expectation turned over, `red = holds(found, fault)`: this one, the next two, and the two ends below that have lines.)
line(
    "with PLANTS, a line that held what is right says its wrong expectation RED, with of what, the wrong expectation and what is held",
    () => {
        const w = walk({ plants: true });
        w.hold("whose session the host has", "alice1", "alice1", "bob1");
        return w.said;
    },
    (got) => same(got, ['     WRONG EXPECTATION, whose session the host has: "bob1" held in place of "alice1": RED at this line, as it must be']),
);
line(
    "with PLANTS, a wrong expectation that IS what is right is said NOT RED: that line holds nothing",
    () => {
        const w = walk({ plants: true });
        w.hold("how many keys the vault keeps", 1, 1, 1);
        return w.said;
    },
    (got) => same(got, ["     WRONG EXPECTATION, how many keys the vault keeps: 1 held in place of 1: NOT RED: THIS LINE HOLDS NOTHING"]),
);
line(
    "with PLANTS, a comparison of the line's own that cannot tell the wrong expectation from what is right is said NOT RED",
    () => {
        const anything = () => true;
        const w = walk({ plants: true });
        w.hold("a thing", "found", "wanted", "wrong", anything);
        return w.said.map((words) => words.replace(/^.*: (RED|NOT RED).*$/, "$1"));
    },
    (got) => same(got, ["NOT RED"]),
);
// (Red with the throw taken out: what is wrong is then counted, and its wrong expectation said. And red with
// `wrong.length > 0 &&` taken out of `wrongEnd`: an end with no line is then well.)
line(
    "with PLANTS, WHAT IS RIGHT IS HELD FIRST: what is wrong fails at the line as without, nothing is said of a wrong expectation, nothing counts",
    () => {
        const w = walk({ plants: true });
        const threw = thrown(() => w.hold("whose session the host has", "bob1", "alice1", "carol1"));
        return { threw, said: w.said, made: w.made(), end: w.wrongEnd().well };
    },
    (got) => same(got, { threw: 'whose session the host has: found "bob1", where "alice1" is held', said: [], made: 0, end: false }),
);
// (Red with `wrong.every(...)` made `wrong.some(...)`: the next one. Red with the list's "RED    " and "NOT RED" turned over: both.)
line(
    "the end with every wrong expectation red: how many were held, each with RED before its words, the closing sentence, and well",
    () => {
        const w = walk({ plants: true });
        w.hold("the first thing", "a", "a", "b");
        w.hold("the second thing", [1, 2], [1, 2], [2, 1]);
        return w.wrongEnd();
    },
    (got) =>
        same(got, {
            lines: "\nTHE WRONG-EXPECTATION LINES (PLANTS=1): 2 were held, each in place of what is right, at its own line:\n   RED     the first thing\n   RED     the second thing\nEVERY WRONG EXPECTATION TURNED ITS LINE RED.",
            well: true,
        }),
);
line(
    "the end with ONE wrong expectation not red among those that are: it is listed NOT RED, the closing sentence says so, and the run is not well",
    () => {
        const w = walk({ plants: true });
        w.hold("the first thing", "a", "a", "b");
        w.hold("the thing that holds nothing", "a", "a", "a");
        return w.wrongEnd();
    },
    (got) =>
        same(got, {
            lines: "\nTHE WRONG-EXPECTATION LINES (PLANTS=1): 2 were held, each in place of what is right, at its own line:\n   RED     the first thing\n   NOT RED the thing that holds nothing\nNOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above.",
            well: false,
        }),
);
// (Red with `wrong.length > 0 &&` taken out.)
line(
    "the end with PLANTS and NO line held at all is not well: a run that reached nothing shows nothing",
    () => walk({ plants: true }).wrongEnd().well,
    (got) => got === false,
);

// ------------------------------------------------------------------ III: the count
/** A walk of `whole` that made `lines` hold lines. */
const counted = (whole, lines, plants = false) => {
    const w = walk({ whole, plants });
    for (let n = 0; n < lines; n += 1) w.hold(`thing ${n + 1}`, n, n, n + 1);
    return w;
};
// (Red with `made === whole` made `made >= whole`: the third. With `<=`: the second. All of III, and the first and the
// third of I, are red with the count made after `if (!plants) return;`: see the last.)
line(
    "as many lines made as a whole walk makes: said so, and well",
    () => counted(3, 3).holdsEnd(),
    (got) => same(got, { line: "\nTHE HOLD LINES: 3 were made: as many as a whole walk makes.", well: true }),
);
line(
    "ONE FEWER, a line that was not reached: both numbers are said, and the run is not well",
    () => counted(3, 2).holdsEnd(),
    (got) => same(got, { line: "\nTHE HOLD LINES: 2 were made: A WHOLE WALK MAKES 3. A LINE THAT HOLDS SOMETHING WAS NOT REACHED, OR ONE WAS MADE TWICE.", well: false }),
);
line(
    "ONE MORE, a line made twice: both numbers are said, and the run is not well",
    () => counted(3, 4).holdsEnd(),
    (got) => same(got, { line: "\nTHE HOLD LINES: 4 were made: A WHOLE WALK MAKES 3. A LINE THAT HOLDS SOMETHING WAS NOT REACHED, OR ONE WAS MADE TWICE.", well: false }),
);
// (Red with the case of no number taken out: nothing is then as many as `undefined`.)
line(
    "a walk that names no number for a whole walk: the count is said, said not to be held, and the run is well for it",
    () => counted(undefined, 2).holdsEnd(),
    (got) => same(got, { line: "\nTHE HOLD LINES: 2 were made. The count is not held in this run (the walk names no number for a whole walk).", well: true }),
);
// (Red with the count made after `if (!plants) return;`, so that a line counts only with PLANTS.)
line(
    "the count is the same with PLANTS and without: a line that held counts one either way, and its wrong expectation does not count",
    () => ({ without: counted(3, 3, false).made(), with: counted(3, 3, true).made(), saidWith: counted(3, 3, true).said.length }),
    (got) => same(got, { without: 3, with: 3, saidWith: 3 }),
);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
