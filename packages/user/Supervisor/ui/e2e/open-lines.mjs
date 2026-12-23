// LINES THAT ARE OPEN: a line of a walk that is red for a FILED fault of a page, and stays red until the page is
// mended. One notion for every walk of this folder (flows.mjs's rows, the checks of the walks on signin-lib.mjs).
//
// An open line is walked and held as every other. Its walk lists it by its id, with the issue it is open for and
// the words it fails with. What then happens to it is decided here, and nowhere softened:
//
//   IT FAILS AS LISTED   it is printed in full with "OPEN (issue N)" where "FAIL" would stand, counted apart, named
//                        again at the end of the run, and THE RUN DOES NOT FAIL FOR IT.
//   IT HOLDS             that is a FAILURE ("NO LONGER OPEN"): the day the page is mended the mark is taken off the
//                        list, or the walk is red. A mark never outlives its fault.
//   IT FAILS OTHERWISE   with words the list does not have, or without some the list has: a FAILURE as any other,
//                        which says so ("NOT AS LISTED"). A second fault is not hidden under a filed one, and a
//                        fault that was mended in part is seen.
//
// A line that is listed and was walked without being judged at all is a failure too (`unjudged`): the list is then
// not what the walk showed.
//
// NOT YET ON THIS MODULE, AND NOT FORGOTTEN: sign-out-kept-apart.mjs holds its open lines by the same rules in lines
// of its own (OPEN_ON_HEAD), which another branch is rewriting. It moves onto this module on whichever of the two
// branches lands second.

/**
 * The open lines of one walk. `listed`: { <the line's id>: { issue: "<number>", says: [<RegExp>, ...], note } }:
 * `says` are the words the line fails with, each of which must be among its failures, and none of its failures may
 * be other than one of them; `note`, where there is one, is said with the issue wherever the line is printed as open
 * (what is still to be confirmed of it). An empty list (a mode in which nothing is open) judges every line as any
 * other.
 */
export const openLines = (listed = {}) => {
    /** The ids that failed as listed, in the order they were walked. */
    const open = [];
    const judged = new Set();
    return {
        /** The issue the line `id` is open for; nothing where it is not on the list. */
        issue: (id) => listed[id]?.issue,
        /**
         * The line `id` was walked and ended with `fails`: what it failed with, in words; none where it held.
         * Gives `{ open: "<issue>" }` where it failed as listed, and otherwise `{ fails }`: what the line is to be
         * counted as having failed with (its own failures for a line that is not listed; the reason, first, for a
         * listed line that held or failed otherwise).
         */
        judge: (id, fails) => {
            const line = listed[id];
            if (!line) return { fails };
            judged.add(id);
            if (!fails.length) return { fails: [`NO LONGER OPEN: this line holds. Take ${id} off the list of open lines (issue ${line.issue}).`] };
            const other = fails.filter((said) => !line.says.some((words) => words.test(said)));
            const missing = line.says.filter((words) => !fails.some((said) => words.test(said)));
            if (other.length || missing.length)
                return {
                    fails: [
                        `NOT AS LISTED: ${id} is open for issue ${line.issue}, and failed otherwise than the list says${other.length ? ` (not listed: ${other.length} of what follows)` : ""}${missing.length ? ` (listed and not seen: ${missing.map(String).join(", ")})` : ""}.`,
                        ...fails,
                    ],
                };
            open.push(id);
            return { open: line.issue };
        },
        /** What stands where "FAIL" would, for a line that failed as listed. */
        mark: (id) => `OPEN (issue ${listed[id].issue}${listed[id].note ? `, ${listed[id].note}` : ""})`,
        /** The lines that failed as listed. */
        seen: () => [...open],
        /** Of the listed lines among `walked` (ids), those that were never judged. */
        unjudged: (walked) => Object.keys(listed).filter((id) => walked.includes(id) && !judged.has(id)),
        /** For a run's last line: "2 open (issue 3252: a, b)"; nothing where none is. */
        summary: () => {
            if (!open.length) return "";
            const issues = [...new Set(open.map((id) => listed[id].issue))];
            return `${open.length} open (${issues.map((issue) => `issue ${issue}: ${open.filter((id) => listed[id].issue === issue).join(", ")}`).join("; ")})`;
        },
    };
};
