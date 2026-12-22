// The guide of a person's image and the credit for the robots' drawings (src/image-guide.ts): the credit says what
// the drawings' licence asks of whoever shows them, and each example of the guide shows what its line says.
import assert from "node:assert/strict";
import { test } from "node:test";

const { GUIDE_PICTURE, IMAGE_GUIDE, ROBOT_CREDIT, robotCredit } = await import("../src/image-guide.ts");
const { personCoin } = await import("../src/person-coin.ts");
const { ROBOT_PARTS } = await import("../src/robot-parts.ts");

const example = (id) => IMAGE_GUIDE.examples.find((one) => one.id === id);
/** An example's image as a page draws it. */
const drawn = (image) => personCoin(image.account, { size: 56, picture: image.picture ? GUIDE_PICTURE : undefined, rim: image.rim, robots: ROBOT_PARTS });
const sentences = (words) => words.split(/(?<=[.?!])\s+/).filter(Boolean);

test("the credit says what the licence asks: who drew the robots, where they are from, the licence by name with its own page, and that changes were made", () => {
    const whole = robotCredit();
    assert.match(whole, /\bby Zikri Kader\b/);
    assert.match(whole, /\bfrom Robohash \(robohash\.org\)/);
    assert.match(whole, /Creative Commons Attribution licence \(CC BY 4\.0\)/);
    assert.match(whole, /\bwith changes\b/);
    assert.equal(ROBOT_CREDIT.licence.href, "https://creativecommons.org/licenses/by/4.0/");
});

test("the licence's name is what a page makes the link: the whole sentence has it once, between the words before and after, and is one sentence", () => {
    const whole = robotCredit();
    assert.equal(whole.indexOf(ROBOT_CREDIT.licence.words), ROBOT_CREDIT.before.length);
    assert.equal(whole.split(ROBOT_CREDIT.licence.words).length, 2);
    assert.equal(whole.slice(ROBOT_CREDIT.before.length + ROBOT_CREDIT.licence.words.length), ROBOT_CREDIT.after);
    assert.equal(sentences(whole).length, 1);
    assert.match(whole, /^The robots .*\.$/);
    assert.doesNotMatch(whole, / {2}| ,| \./);
});

test("the guide's title is the question it answers, and each example has one or two sentences and something to show", () => {
    assert.match(IMAGE_GUIDE.title, /^Why .*\?$/);
    assert.equal(new Set(IMAGE_GUIDE.examples.map((one) => one.id)).size, IMAGE_GUIDE.examples.length);
    for (const one of IMAGE_GUIDE.examples) {
        assert.ok(one.images.length >= 1, one.id);
        const said = sentences(one.line);
        assert.ok(said.length >= 1 && said.length <= 2, `${one.id}: ${one.line}`);
        for (const sentence of said) assert.match(sentence, /^[A-Z].*\.$/, one.id);
    }
});

test("the copy: two accounts that show one picture and one name, and whose rims differ", () => {
    const [own, copy] = example("copy").images;
    assert.equal(example("copy").images.length, 2);
    assert.notEqual(own.account, copy.account);
    assert.deepEqual([own.picture, own.rim, copy.picture, copy.rim], [true, true, true, true]);
    assert.ok(own.called && own.called === copy.called);
    assert.notDeepEqual(drawn(own).recipe.rim, drawn(copy).recipe.rim);
    assert.match(example("copy").line, /copy/);
});

test("the robot that becomes a picture: one account, its robot first and then its picture, in the same rim", () => {
    const one = example("picture");
    assert.equal(one.becomes, true);
    assert.deepEqual(
        one.images.map((image) => [image.account === one.images[0].account, image.picture, image.rim]),
        [
            [true, false, true],
            [true, true, true],
        ],
    );
    const [robot, picture] = one.images.map(drawn);
    assert.ok(robot.svg.includes("<g transform=") && !robot.svg.includes("<image "), "the first is drawn as a robot");
    assert.ok(picture.svg.includes("<image ") && !picture.svg.includes("<g transform="), "the second is drawn as a picture");
    assert.match(one.line, /robot/);
    // (Only an example in which one thing becomes another has the arrow.)
    for (const other of IMAGE_GUIDE.examples) if (other.id !== "picture") assert.equal(other.becomes, false, other.id);
});

test("no rim: a picture alone, drawn with nothing of a rim round it", () => {
    const one = example("no-rim");
    assert.deepEqual(
        one.images.map((image) => [image.picture, image.rim]),
        [[true, false]],
    );
    const rimmed = drawn({ ...one.images[0], rim: true }).svg;
    const bare = drawn(one.images[0]).svg;
    assert.ok(bare.includes("<image ") && bare.length < rimmed.length);
    assert.match(one.line, /no rim/);
});

test("the examples' picture is in the page: an image as a data address, with nothing in it that is fetched", () => {
    assert.ok(GUIDE_PICTURE.startsWith("data:image/svg+xml,"));
    const markup = decodeURIComponent(GUIDE_PICTURE.slice("data:image/svg+xml,".length));
    assert.match(markup, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 \d+ \d+">.*<\/svg>$/);
    assert.doesNotMatch(markup.replace('xmlns="http://www.w3.org/2000/svg"', ""), /https?:|href|url\(/);
});
