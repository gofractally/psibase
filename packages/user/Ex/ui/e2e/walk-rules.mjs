// WHAT THE EXCHANGE'S NODE WALK DECIDES WITH NO BROWSER AND NO CHAIN (ex-walk.mjs, walk-lib.mjs). Given texts and
// figures, answering words: tested by walk-rules.test.mjs in the page's unit gate.

// ------------------------------------------------------------------ signed out: what is left of a person, and the way back
/**
 * THE FIGURES OF A PERSON'S PAGE THAT ARE THEIRS TO A READER: of the cells given (their balances as their page wrote
 * them), the numbers of eight digits or more. A shorter one (1,000; 50) is also a price, a fee or a pool's size on
 * any visitor's page, and names nobody.
 */
export const marksOf = (cells) => [...new Set(cells.map((cell) => String(cell).trim()).filter((cell) => /^[\d,]+(\.\d+)?$/.test(cell) && cell.replace(/\D/g, "").length >= 8))];
/** WHAT OF THOSE IS DRAWN: `texts`, the words of EVERY document of a tab (its page and each frame, `{ where, text }`). Each one found, with where. */
export const shownOf = (texts, marks) => texts.flatMap(({ where, text }) => marks.filter((mark) => String(text).includes(mark)).map((mark) => `"${mark}" in ${where}`));
/**
 * WHERE THE SIGN-IN PAGE BRINGS THE PERSON BACK TO IS THE EXCHANGE AT THE PLACE ASKED FOR: the exchange's own address
 * with that place (the node sent the tab on), or Home's address of the exchange at that place (Home did, with its
 * own address as where to come back to). `app`, `path`: what the sign-in page was told. `place`: path and query.
 */
export const comesBackTo = (app, path, place) => (app === "ex" && path === place) || (app === "home" && path === `/@ex${place}`);
