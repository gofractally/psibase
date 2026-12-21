// What a screen says besides its rows, as a first draw gives it (no browser: the markup).
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Answer } from "./picture";
import { Answered, Failed, NOTHING, NOT_KNOWN, NotUpdating, whyNot } from "./states";

const text = (html: string) =>
    html
        .replace(/<[^>]+>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
const tag = (html: string, testid: string) => {
    const found = [...html.matchAll(new RegExp(`<[a-z]+[^>]*data-testid="${testid}"[^>]*>`, "g"))].map((m) => m[0]);
    assert.equal(found.length, 1, `one ${testid}`);
    return found[0];
};
const never = () => assert.fail("nothing was asked for");
const LOST = { kind: "lost", text: "The connection to the node was lost." };

test("while the chain is followed nothing is said of updating (fault caught: the notice on every screen)", () => {
    assert.equal(renderToStaticMarkup(<NotUpdating notFollowed={null} onReadAgain={never} />), "");
});

test("not updating by itself: said in one line, the reason behind the i in the plugin's words, and a way to read again", () => {
    const html = renderToStaticMarkup(<NotUpdating notFollowed={LOST} onReadAgain={never} />);
    assert.match(tag(html, "not-updating"), / role="status"/);
    assert.match(tag(html, "not-updating"), / data-kind="lost"/);
    // The reason is not on the screen until it is asked for.
    assert.match(tag(html, "info"), / aria-expanded="false"/);
    assert.match(tag(html, "info"), / aria-label="Why it is not updating"/);
    assert.match(tag(html, "info-text"), / hidden=""/);
    assert.equal(text(/data-testid="info-text">(.*?)<\/span>/.exec(html)![1]), "lost: The connection to the node was lost.");
    assert.equal(text(html), "Not updating by itself right now. i lost: The connection to the node was lost. Read again");
    assert.match(tag(html, "read-again"), /^<button type="button"/);
    assert.doesNotMatch(html, UNWANTED);
});

test("why it is not updating, as the plugin says it: the kind and the words, either alone where the other is empty, and no i where there is nothing to say", () => {
    assert.equal(whyNot(LOST), "lost: The connection to the node was lost.");
    assert.equal(whyNot({ kind: "", text: "Another account signed in." }), "Another account signed in.");
    assert.equal(whyNot({ kind: "too-slow", text: "" }), "too-slow");
    assert.equal(whyNot({ kind: "", text: "" }), "");
    const bare = renderToStaticMarkup(<NotUpdating notFollowed={{ kind: "", text: "" }} onReadAgain={never} />);
    assert.equal(text(bare), "Not updating by itself right now. Read again");
    assert.doesNotMatch(bare, /data-testid="info"/);
});

test("a field of the picture that is not known yet says so, and draws no rows (fault caught: nobody yet said before the first answer)", () => {
    const html = renderToStaticMarkup(
        <Answered<number[]> answer={{ state: "unknown" }} empty={(rows) => rows.length === 0} nothing={NOTHING.people} onReadAgain={never}>
            {() => assert.fail("no rows are drawn")}
        </Answered>,
    );
    assert.equal(text(html), NOT_KNOWN);
    assert.equal(NOT_KNOWN, "Not known yet.");
    assert.match(html, /data-testid="not-known"/);
});

test("a field that failed: the failure's words as they are, and Read again; nothing shown before is drawn as if it held", () => {
    // (As they are: no full stop put after them, no word changed.)
    const answer: Answer<number[]> = { state: "failed", words: "not-signed-in" };
    const html = renderToStaticMarkup(
        <Answered<number[]> answer={answer} empty={(rows) => rows.length === 0} nothing={NOTHING.history} onReadAgain={never}>
            {() => assert.fail("no rows are drawn")}
        </Answered>,
    );
    assert.equal(/data-testid="failed-words">(.*?)<\/p>/.exec(html)![1], "not-signed-in");
    assert.match(tag(html, "failed-words"), / role="alert"/);
    assert.equal(text(html), "not-signed-in Read again");
    assert.equal(text(renderToStaticMarkup(<Failed words="The node did not answer: try again." onReadAgain={never} />)), "The node did not answer: try again. Read again");
});

test("nothing there: each screen's own sentence; and rows where there are some", () => {
    assert.deepEqual(NOTHING, {
        people: "Nobody yet. Extend somebody good will, or record a favor somebody showed you.",
        history: "Nothing was recorded yet.",
        requests: "No requests yet.",
    });
    const of = (rows: number[]) =>
        renderToStaticMarkup(
            <Answered answer={{ state: "known", value: rows }} empty={(value) => value.length === 0} nothing={NOTHING.requests} onReadAgain={never}>
                {(value) => <ul data-testid="rows">{value.length} rows</ul>}
            </Answered>,
        );
    assert.equal(text(of([])), "No requests yet.");
    assert.match(of([]), /data-testid="nothing"/);
    assert.equal(text(of([1, 2])), "2 rows");
    assert.doesNotMatch(of([1, 2]), /nothing|not-known|failed/);
    for (const sentence of Object.values(NOTHING)) assert.doesNotMatch(sentence, UNWANTED);
});
