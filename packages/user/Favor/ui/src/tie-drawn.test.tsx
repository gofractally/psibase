// The bar and the ring as a first draw gives them (no browser: the markup). What a pull does is the knob's
// state (knob.test.ts) and the figures (draw.test.ts); a real pull is walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Drawn, arc, point } from "./draw";
import { Asked, Stands, TieBar, TieMove, TieRing, middleSize } from "./tie-drawn";

const USD = { letters: "USD", places: 2 };
const tie = (shownToYou: number, shownByYou: number, youExtend: number, theyExtend: number): Drawn => ({
    shownToYou: BigInt(shownToYou),
    shownByYou: BigInt(shownByYou),
    youExtend: BigInt(youExtend),
    theyExtend: BigInt(theyExtend),
});
const bob = tie(3500, 0, 10000, 10000);
const carol = tie(0, 12000, 40000, 5000);
const nothing = { onSet: () => assert.fail("nothing was set"), onExact: () => assert.fail("nothing was asked") };
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ").trim();
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
/** The style of the one element with this class or test id. */
const styleOf = (html: string, mark: string) => {
    const m = new RegExp(`<[^>]*(?:class|data-testid)="${mark}"[^>]*>`).exec(html);
    assert.ok(m, `${mark} is drawn`);
    return /style="([^"]*)"/.exec(m[0])?.[1] ?? "";
};

test("the bar of a tie: their end at the left, zero where the two are even, what stands filled toward its side, the knob at your end", () => {
    const html = renderToStaticMarkup(<TieBar who="bob" unit={USD} tie={bob} {...nothing} />);
    assert.match(html, /data-testid="tie-bar" data-side="them" data-yours="10000" data-span="20000" data-wait="0"/);
    assert.equal(styleOf(html, "fd-track"), "left:0.000%;width:84.000%");
    assert.equal(styleOf(html, "fd-fill fd-them"), "left:32.500%;width:17.500%");
    assert.equal(styleOf(html, "fd-over fd-them"), "left:0.000%;width:0.000%");
    assert.equal(styleOf(html, "fd-zero"), "left:42.000%");
    assert.equal(styleOf(html, "their-end"), "left:0.000%");
    assert.equal(styleOf(html, "knob"), "left:84.000%");
    assert.equal(text(html), "100.00 USD bob has shown you 35.00 USD · room for 65.00 more");
    assert.doesNotMatch(html, /tie-set|tie-cancel|tie-note/, "nothing waits: no Set, no Cancel");
});

test("the knob is a slider a screen reader is told the exact amount of; their end is a button that is theirs", () => {
    const html = renderToStaticMarkup(<TieBar who="bob" unit={USD} tie={bob} {...nothing} />);
    assert.match(html, /role="slider" aria-label="the good will you extend bob" aria-valuemin="0" aria-valuenow="100" aria-valuetext="100.00 USD"/);
    assert.match(html, /<button type="button" class="fd-end"[^>]*aria-label="the good will bob extends you"/);
    assert.doesNotMatch(html, /aria-disabled/);
});

test("the faces handed in stand at the lane's two ends, theirs first", () => {
    const html = renderToStaticMarkup(<TieBar who="bob" unit={USD} tie={bob} face={<span id="them" />} me={<span id="me" />} {...nothing} />);
    assert.ok(html.indexOf('id="them"') < html.indexOf("fd-lane") && html.indexOf("fd-lane") < html.indexOf('id="me"'));
});

test("what you have shown is filled on your side, in your hue", () => {
    const html = renderToStaticMarkup(<TieBar who="carol" unit={USD} tie={carol} {...nothing} />);
    assert.match(html, /data-side="you"/);
    assert.equal(styleOf(html, "fd-fill fd-you"), `left:${((5000 / 45000) * 100).toFixed(3)}%;width:${((12000 / 45000) * 100).toFixed(3)}%`);
    assert.equal(text(html), "400.00 USD you have shown carol 120.00 USD · room for 280.00 more");
});

test("ties drawn to one scale share their zero", () => {
    const others = [
        { theirs: 10000n, yours: 10000n },
        { theirs: 5000n, yours: 40000n },
    ];
    const one = renderToStaticMarkup(<TieBar who="bob" unit={USD} tie={bob} others={others} {...nothing} />);
    const two = renderToStaticMarkup(<TieBar who="carol" unit={USD} tie={carol} others={others} {...nothing} />);
    assert.equal(styleOf(one, "fd-zero"), styleOf(two, "fd-zero"));
    assert.equal(styleOf(one, "fd-zero"), "left:16.800%");
});

test("a tie with no good will either way has a lane of a hundred of its unit to pull into", () => {
    const html = renderToStaticMarkup(<TieBar who="dan" unit={{ letters: "XAU", places: 4 }} tie={tie(0, 0, 0, 0)} {...nothing} />);
    assert.equal(styleOf(html, "knob"), "left:0.000%");
    assert.equal(styleOf(html, "fd-track"), "left:0.000%;width:0.000%");
    assert.equal(text(html), "0.00 XAU evened out · room for 0.00 XAU from dan and 0.00 from you");
});

test("a small tie fills its own lane; what an empty lane holds is for an empty one alone", () => {
    const html = renderToStaticMarkup(<TieBar who="hana" unit={{ letters: "HOUR", places: 2 }} tie={tie(0, 150, 800, 400)} empty={1000000n} {...nothing} />);
    assert.equal(styleOf(html, "fd-track"), "left:0.000%;width:84.000%");
    assert.equal(styleOf(html, "knob"), "left:84.000%");
});

test("a change of yours the chain has not said yet: said, and the knob rests", () => {
    for (const html of [renderToStaticMarkup(<TieBar who="bob" unit={USD} tie={bob} pending {...nothing} />), renderToStaticMarkup(<TieRing who="bob" unit={USD} tie={bob} half={40000n} pending {...nothing} />)]) {
        assert.match(text(html), /room for 65\.00 more · waiting for the chain$/);
        assert.match(html, /role="slider"[^>]*aria-disabled="true"/);
    }
});

test("how things stand, in words", () => {
    const said = (t: Drawn) => text(renderToStaticMarkup(<Stands who="bob" unit={USD} tie={t} />));
    assert.equal(said(tie(3500, 0, 10000, 10000)), "bob has shown you 35.00 USD · room for 65.00 more");
    assert.equal(said(tie(0, 2500, 10000, 10000)), "you have shown bob 25.00 USD · room for 75.00 more");
    assert.equal(said(tie(0, 0, 10000, 20000)), "evened out · room for 200.00 USD from bob and 100.00 from you");
    // Good will lowered under what stands, on either side.
    assert.equal(said(tie(0, 12000, 5000, 5000)), "you have shown bob 120.00 USD · 70.00 stands beyond what you now extend; no room for more until it comes back");
    assert.equal(said(tie(3000, 0, 2000, 1000)), "bob has shown you 30.00 USD · 20.00 stands beyond what bob now extends; no room for more until some goes back");
    for (const t of [tie(3500, 0, 10000, 10000), tie(0, 2500, 10000, 10000), tie(0, 0, 1, 1), tie(0, 12000, 5000, 5000), tie(3000, 0, 2000, 1000)]) assert.doesNotMatch(said(t), UNWANTED);
});

test("what you would extend, while it waits for Set", () => {
    const asked = (t: Drawn, want: number) => text(renderToStaticMarkup(<Asked who="bob" unit={USD} tie={t} want={BigInt(want)} />));
    assert.equal(asked(bob, 15000), "you would extend bob 150.00 USD of good will (now 100.00)");
    assert.equal(asked(bob, 0), "you would end the good will you extend bob (now 100.00)");
    assert.equal(asked(carol, 5000), "you would extend bob 50.00 USD of good will (now 400.00) · 70.00 would stand beyond it; no room for more until it comes back");
    assert.equal(asked(carol, 0), "you would end the good will you extend bob (now 400.00) · 120.00 would stand beyond it; no room for more until it comes back");
    assert.doesNotMatch(asked(carol, 5000), UNWANTED);
});

test("the ring: the same tie wrapped round, the largest side of the unit half of it", () => {
    const html = renderToStaticMarkup(<TieRing who="bob" unit={USD} tie={bob} half={40000n} {...nothing} />);
    assert.match(html, /data-testid="tie-ring" data-side="them" data-yours="10000" data-half="40000" data-wait="0"/);
    // Their track to the left of the zero mark, yours to the right: 100 of 400 is an eighth of the ring each.
    assert.ok(html.includes(`<path class="fd-rt" d="${arc(0, -45)}"`));
    assert.ok(html.includes(`<path class="fd-rt" d="${arc(0, 45)}"`));
    assert.ok(html.includes(`<path class="fd-rf fd-them" d="${arc(0, -15.75)}"`));
    assert.doesNotMatch(html, /ring-over/);
    const [kx, ky] = point(45);
    const [ex, ey] = point(-45);
    assert.ok(html.includes(`transform="translate(${kx} ${ky})"`), "the knob at your end");
    assert.ok(html.includes(`cx="${ex}" cy="${ey}"`), "their end at theirs");
    assert.match(html, /aria-label="you and bob, in USD"/);
    assert.match(html, /<b>bob<\/b><span class="fd-unit">USD<\/span>/);
    assert.match(text(html), /bob has shown you 35\.00 USD · room for 65\.00 more$/);
});

test("the ring of the largest side goes half way round; a side larger than the unit's largest makes the scale its own", () => {
    const html = renderToStaticMarkup(<TieRing who="carol" unit={USD} tie={carol} half={40000n} {...nothing} />);
    assert.ok(html.includes(`<path class="fd-rt" d="${arc(0, 180)}"`));
    assert.ok(html.includes(`<path class="fd-rf fd-you" d="${arc(0, 54)}"`));
    // Handed a half that is too small (the unit's other ties, without this one): it is never drawn past half.
    const small = renderToStaticMarkup(<TieRing who="carol" unit={USD} tie={carol} half={10000n} {...nothing} />);
    assert.match(small, /data-half="40000"/);
    assert.ok(small.includes(`<path class="fd-rt" d="${arc(0, 180)}"`));
});

test("the ring draws what stands beyond a lowered end apart, from that end on", () => {
    const yours = renderToStaticMarkup(<TieRing who="carol" unit={USD} tie={tie(0, 12000, 5000, 5000)} half={40000n} {...nothing} />);
    assert.match(yours, /class="fd-ring fd-past"/);
    assert.ok(yours.includes(`<path class="fd-rf fd-you" d="${arc(0, 22.5)}"`));
    assert.ok(yours.includes(`<g class="fd-you"><path class="fd-ro" d="${arc(22.5, 54)}"`));
    const theirs = renderToStaticMarkup(<TieRing who="bob" unit={USD} tie={tie(3000, 0, 2000, 1000)} half={40000n} {...nothing} />);
    assert.doesNotMatch(theirs, /fd-past/, "the knob is marked only for what stands beyond YOUR end");
    assert.ok(theirs.includes(`<path class="fd-rf fd-them" d="${arc(0, -4.5)}"`));
    assert.ok(theirs.includes(`<g class="fd-them"><path class="fd-ro" d="${arc(-4.5, -13.5)}"`));
});

test("the amount in the middle of the ring is written smaller the longer it is, never past the ring", () => {
    assert.equal(middleSize("150.00"), 10.5);
    assert.equal(middleSize("1234567.89"), 10.5);
    assert.equal(middleSize("18446744073.709551615"), 6.2);
    // About 0.6 of its size a figure: what is written stays inside the ring's 83 across.
    for (const text of ["0", "150.00", "1234567.8901", "12345678901.23", "184467440737095516.15"]) assert.ok(text.length * 0.6 * middleSize(text) <= 83 || middleSize(text) === 5.5, text);
    const html = renderToStaticMarkup(<TieRing who="bob" unit={USD} tie={bob} half={40000n} {...nothing} />);
    assert.match(html, /<tspan class="fd-rv1" x="60" y="60" style="font-size:10.5px">100\.00<\/tspan>/);
});

test("what a favor would do, drawn before it is recorded: what stands stays, what it adds is set apart, the amount rides over it, the words say how things would stand", () => {
    // bob has shown you 35.00 of 100.00; he shows you 10.00 more.
    const html = renderToStaticMarkup(<TieMove who="bob" unit={USD} tie={bob} by={-1000n} />);
    assert.match(html, /data-testid="tie-move" data-now="-3500" data-then="-4500"/);
    assert.equal(styleOf(html, "fd-track"), "left:0.000%;width:84.000%");
    assert.equal(styleOf(html, "fd-seg fd-stays fd-them"), "right:50.000%;width:17.500%");
    // Held at its end nearer even (a part too thin to see grows away from even): 35.00 from even, 5.00% of the lane wide.
    assert.equal(styleOf(html, "fd-seg fd-comes fd-them"), "right:67.500%;width:5.000%");
    assert.doesNotMatch(html, /fd-goes/);
    assert.equal(styleOf(html, "fd-zero"), "left:42.000%");
    assert.equal(styleOf(html, "fd-tip fd-moves"), "left:25.200%");
    assert.match(text(html), /10\.00 USD after it: bob has shown you 45\.00 USD · room for 55\.00 more/);
    // No knob and no button: nothing is set or recorded from this drawing.
    assert.doesNotMatch(html, /data-testid="knob"|<button/);
    assert.doesNotMatch(html, UNWANTED);
});

test("a favor returned is drawn as taken away, hollow, from the far end of what you have shown (fault caught: a return drawn as growth, or from zero)", () => {
    // You have shown carol 120.00 (you extend 400.00, she 50.00); she returned 20.00.
    const html = renderToStaticMarkup(<TieMove who="carol" unit={USD} tie={carol} by={-2000n} />);
    assert.equal(styleOf(html, "fd-seg fd-stays fd-you"), `left:${((5000 / 45000) * 100).toFixed(3)}%;width:${((10000 / 45000) * 100).toFixed(3)}%`);
    assert.equal(styleOf(html, "fd-seg fd-goes fd-you"), `left:${((15000 / 45000) * 100).toFixed(3)}%;width:${((2000 / 45000) * 100).toFixed(3)}%`);
    assert.doesNotMatch(html, /fd-comes/);
    assert.match(text(html), /20\.00 USD after it: you have shown carol 100\.00 USD · room for 300\.00 more/);
});

test("a favor that takes what stands across zero: all that stood goes, what stands after comes on the other side", () => {
    const html = renderToStaticMarkup(<TieMove who="bob" unit={USD} tie={tie(0, 1000, 10000, 10000)} by={-1500n} />);
    assert.match(html, /data-now="1000" data-then="-500"/);
    assert.equal(styleOf(html, "fd-seg fd-goes fd-you"), "left:50.000%;width:5.000%");
    assert.equal(styleOf(html, "fd-seg fd-comes fd-them"), "right:50.000%;width:2.500%");
    assert.doesNotMatch(html, /fd-stays/);
    assert.match(text(html), /15\.00 USD after it: bob has shown you 5\.00 USD · room for 95\.00 more/);
});

test("nothing typed yet: the lane as it stands, and no amount over it", () => {
    const html = renderToStaticMarkup(<TieMove who="bob" unit={USD} tie={bob} by={0n} />);
    assert.match(html, /data-now="-3500" data-then="-3500"/);
    assert.doesNotMatch(html, /fd-moves|fd-comes|fd-goes/);
    assert.match(text(html), /as it stands: bob has shown you 35\.00 USD · room for 65\.00 more/);
});
