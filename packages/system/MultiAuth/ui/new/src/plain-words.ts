// WORDS A PERSON DOES NOT HAVE. They are how the people who build this talk among themselves ("press", "sent at
// your own press", "satisfied", "the form underneath", "stand-in"), or what the thing is made of ("plugin", "chain",
// "service", "multi-sig"). Somebody who opens the page has no such words: what is drawn says what happens to them.
//
// ONE LIST. The first page, its making form, its rows, its "i" texts, "How it works", the long text behind it and
// the mock's own notes draw none of these; the unit tests and the picture walk both hold that with this list and
// no other.
//
// ("send" and "sends" are a person's words: a count on the list says "1 to send". "sent", as in "is sent", is not.)
//
// This file imports nothing: the picture walk reads it from its source.

export const NOT_A_PERSONS_WORDS =
    /\bpress(es|ed|ing)?\b|\bsent\b|\bsatisf\w*|\bunderneath\b|\bforms?\b|\bstand-?ins?\b|\bone-owner\b|\bauth[\s-]\w*|\bmulti-?sig\w*|\b1\s+of\s+1\b|\bplugins?\b|\bhooks?\b|\bchains?\b|\bservices?\b|\bmembers?\b/i;

/** The first of them in `text`; "": none. */
export const notAPersonsWord = (text: string): string => NOT_A_PERSONS_WORDS.exec(text)?.[0] ?? "";

/**
 * EVERYTHING THAT IS DRAWN UNDER `root`, EACH PIECE ON A LINE OF ITS OWN: the text, what a control is called for
 * somebody who hears the page, a tip, and the example an empty field shows. (Piece by piece, because the end of one
 * piece and the start of the next are two words to a person and one to `textContent`: "Not sent" and "The name"
 * read there as "Not sentThe name", and "sent" is not found.) It reads nothing outside itself: the picture walk
 * hands it to the browser as it is written here.
 */
export const wordsDrawn = (root: Element): string => {
    const pieces: string[] = [];
    const within = (node: Node) => {
        for (const child of node.childNodes) {
            if (child.nodeType === 3) pieces.push(child.nodeValue ?? "");
            if (child.nodeType !== 1 || ["SCRIPT", "STYLE", "TEMPLATE"].includes(child.nodeName)) continue;
            for (const said of ["aria-label", "title", "placeholder", "alt"]) pieces.push((child as Element).getAttribute(said) ?? "");
            within(child);
        }
    };
    within(root);
    return pieces
        .map((piece) => piece.trim())
        .filter(Boolean)
        .join("\n");
};
