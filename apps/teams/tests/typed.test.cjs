// What a person types into a field with a form, and what the field shows: `|` is the caret.
//   node --test tests/typed.test.cjs      (./build.sh test runs it)
const test = require("node:test");
const assert = require("node:assert/strict");
const { channelName, accountName, done, CHANNEL, ACCOUNT } = require("../site/js/typed.js");

const shown = (convert, typed) => {
    const caret = typed.includes("|") ? typed.indexOf("|") : typed.length;
    const now = convert(typed.replace("|", ""), caret);
    return typed.includes("|") ? `${now.text.slice(0, now.caret)}|${now.text.slice(now.caret)}` : now.text;
};
const table = (convert, rows) => {
    for (const [typed, expected] of rows) assert.equal(shown(convert, typed), expected, `typed ${JSON.stringify(typed)}`);
};

test("a channel's name is put in its form as it is typed", () =>
    table(channelName, [
        ["My New Channel!", "my-new-channel"],
        ["M", "m"],
        ["My ", "my-"],
        ["My  ", "my-"],
        ["my_new", "my-new"],
        ["my - _ new", "my-new"],
        ["#general", "general"],
        ["##dev", "dev"],
        ["-dev", "dev"],
        [" dev", "dev"],
        ["Design 2", "design-2"],
        ["2fast", "2fast"],
        ["café", "caf"],
        ["a/b\\c..d", "abcd"],
        ["../x", "x"],
        ["", ""],
        ["!!!", ""],
        ["x".repeat(40), "x".repeat(CHANNEL)],
        ["a ".repeat(40), "a-".repeat(CHANNEL / 2)],
    ]));

test("the caret stays where the person is typing in a channel's name", () =>
    table(channelName, [
        ["My|", "my|"],
        ["My |Channel", "my-|channel"],
        ["M|y-channel", "m|y-channel"],
        ["|My", "|my"],
        ["my-N|-channel", "my-n|-channel"],
        ["my -|channel", "my-|channel"],
        ["my!|channel", "my|channel"],
        ["#|dev", "|dev"],
        ["#d|ev", "d|ev"],
        ["de  |v", "de-|v"],
        [`${"x".repeat(30)}|`, `${"x".repeat(CHANNEL)}|`],
        [`${"x".repeat(30)}|yy`, `${"x".repeat(CHANNEL)}|`],
        ["ab|" + "x".repeat(30), "ab|" + "x".repeat(CHANNEL - 2)],
    ]));

test("an account's name is put in its form as it is typed", () =>
    table(accountName, [
        ["@Alice", "alice"],
        ["  CarolJens ", "caroljens"],
        ["carol jens", "caroljens"],
        ["a-1", "a-1"],
        ["1alice", "alice"],
        ["-alice", "alice"],
        ["alice_b", "aliceb"],
        ["alice@network", "alicenetwork"],
        ["a/b", "ab"],
        ["", ""],
        ["@", ""],
        ["y".repeat(30), "y".repeat(ACCOUNT)],
    ]));

test("the caret stays where the person is typing in an account's name", () =>
    table(accountName, [
        ["@|alice", "|alice"],
        ["@A|lice", "a|lice"],
        ["car ol|jens", "carol|jens"],
        ["Carol|", "carol|"],
        ["|Carol", "|carol"],
        ["12|ab", "|ab"],
    ]));

test("a name that is done has no hyphen left hanging", () => {
    assert.equal(done("my-new-"), "my-new");
    assert.equal(done("my-new"), "my-new");
    assert.equal(done(channelName("My New ").text), "my-new");
});

test("what a conversion made is not changed by converting it again", () => {
    for (const typed of ["My New Channel!", "#a  b__c", "@Alice B", "x".repeat(50)]) {
        for (const convert of [channelName, accountName]) assert.deepEqual(convert(convert(typed).text).text, convert(typed).text);
    }
});
