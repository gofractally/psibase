// THE HOLD LINES OF A WALK: what a step read, held against what is right, each line with a wrong expectation of its
// own, and all of them counted. The form of manage-keys.mjs (its `hold`, `wrongEnd`, `holdsEnd`), kept in a file of
// its own for the walks that take it from here; and the form of the terminal's walk (rust/psicl
// tests/new_form_walk.py `hold`). No browser and no chain is asked anything here: hold-lines.selftest.mjs holds every
// line of this file in node alone.
//
//   import { holdLines } from "<Supervisor ui e2e>/hold-lines.mjs";
//   const lines = holdLines({ whole: 9 });
//   const { hold } = lines;
//   ...
//   hold("whose session the app's host has", found, "alice1", "bob1");
//   ...
//   const count = lines.holdsEnd();      // where the walk came to its last step
//   const wrong = lines.wrongEnd();
//   <the walk's own end says `${count.line}${wrong.lines}`, and fails where !count.well || !wrong.well>
//
// A LINE: `hold(what, found, wanted, fault)`. `found` is what was read, `wanted` what is held: where they differ the
// step fails at that line, saying both. `fault` is the line's wrong expectation: what would have been read had the
// thing the line is there for gone wrong.
//
// PLANTS=1: THE WRONG-EXPECTATION LINES. Each line, having held what is right, compares what was read with its wrong
// expectation too, in the same comparison at the same line, which must then turn red; the line says so and the walk
// goes on. `wrongEnd` lists them, RED or NOT RED, and such a run ends well only if at least one was held and every
// one was red. What is right is held first at every line, so such a run is the walk as well.
// WHAT THAT SHOWS, AND WHAT NOT. With the comparison `same`, a line that held what is right is red for every other
// expectation BY CONSTRUCTION: it comes out NOT RED only where the wrong expectation written for it IS what is
// right. So such a run shows which hold lines the run REACHED and what was read at each; of a comparison of a
// line's own (`holds`) that it tells the two answers apart; and of a wrong expectation that it is another one. It
// does NOT show that a fault of the pages would be seen at these lines: that is with the pages' own unit tests.
//
// THE COUNT. Each line that held counts one, with PLANTS and without. `whole` is how many a walk makes that came to
// its last step; `holdsEnd` holds the number made against it. Another number is a line that holds something and was
// NOT REACHED, or one made twice, and the walk fails there, saying both numbers. A walk that was stopped early does
// not ask for `holdsEnd`.

/** What was read is what is expected: the same when written out (a list in its order, a record in the order of its names). */
export const same = (found, expected) => JSON.stringify(found) === JSON.stringify(expected);

/**
 * A walk's hold lines. `whole`: how many a whole walk makes (left out: the count is said and not held). `plants`:
 * whether the wrong expectations are held too (PLANTS=1, read once, here). `say`: where a wrong expectation's line is
 * printed.
 */
export const holdLines = ({ whole, plants = process.env.PLANTS === "1", say = console.log } = {}) => {
    /** Each wrong expectation that was held: its line, in words, and whether it turned red. */
    const wrong = [];
    let made = 0;
    /**
     * HELD: `found`, what was read, is what is `wanted`, or this throws, saying both (`what`: of what, in words, with
     * whatever tells a reader where the tab was). `fault`: the wrong expectation of this line. `holds`: the
     * comparison, where it is not `same`.
     */
    const hold = (what, found, wanted, fault, holds = same) => {
        if (!holds(found, wanted)) throw new Error(`${what}: found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
        made += 1;
        if (!plants) return;
        const red = !holds(found, fault);
        wrong.push({ what, red });
        say(`     WRONG EXPECTATION, ${what}: ${JSON.stringify(fault)} held in place of ${JSON.stringify(wanted)}: ${red ? "RED at this line, as it must be" : "NOT RED: THIS LINE HOLDS NOTHING"}`);
    };
    /**
     * For the walk's end with PLANTS=1: every wrong expectation that was held, RED or NOT RED, and whether the run
     * ends well for them (at least one was held, and each turned its line red). Gives the lines, and whether it does.
     * Without PLANTS: no line, and well.
     */
    const wrongEnd = () => {
        if (!plants) return { lines: "", well: true };
        const well = wrong.length > 0 && wrong.every((line) => line.red);
        return {
            lines: `\nTHE WRONG-EXPECTATION LINES (PLANTS=1): ${wrong.length} were held, each in place of what is right, at its own line:${wrong.map((line) => `\n   ${line.red ? "RED    " : "NOT RED"} ${line.what}`).join("")}\n${well ? "EVERY WRONG EXPECTATION TURNED ITS LINE RED." : "NOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above."}`,
            well,
        };
    };
    /**
     * For the end of a WHOLE walk: how many hold lines it made, held against `whole`. Gives the line, and whether the
     * run ends well for it.
     */
    const holdsEnd = () => {
        const said = `\nTHE HOLD LINES: ${made} were made`;
        if (whole === undefined) return { line: `${said}. The count is not held in this run (the walk names no number for a whole walk).`, well: true };
        const well = made === whole;
        return { line: `${said}: ${well ? "as many as a whole walk makes." : `A WHOLE WALK MAKES ${whole}. A LINE THAT HOLDS SOMETHING WAS NOT REACHED, OR ONE WAS MADE TWICE.`}`, well };
    };
    return { plants, hold, wrongEnd, holdsEnd, made: () => made };
};
