// AN OPEN LINE OF A WALK: something the page is known not to do yet, kept by an issue until it does.
//
// While it is not so, the line is said as OPEN with its issue's number, counted apart from the red lines, and fails
// nothing: the walk ends as it would without it. THE DAY IT IS SO, THE WALK IS RED, so that the mark is taken out and
// the line held like any other: an open mark that nobody looks at again cannot stay.
import { red } from "./walk-lib.mjs";

export const opens = [];
/** `holds`: what the line asks for is so now. `what`: the line, said as what a person does not get yet. */
export const open = (tag, issue, holds, what) => {
    if (holds) return void red(tag, `AN OPEN LINE HOLDS NOW (issue ${issue}): ${what}. Take its open mark out of the walk: it is a line like any other from now on`);
    opens.push(`${tag} (issue ${issue}) ${what}`);
    console.log(`     OPEN ${tag} (issue ${issue}) ${what}`);
};
