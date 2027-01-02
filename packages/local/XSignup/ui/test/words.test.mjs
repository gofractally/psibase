// node --test test/
import assert from "node:assert/strict";
import { test } from "node:test";

import { api, beginErrorWords, createsAccounts, failedWords, hostLine, inviteErrorWords, noAccountsWords, providerErrorWords, whyClosedWords } from "../src/common.js";
// The library's reader of the same answers, which these pages cannot import: held to the same words below.
import { failedAnswer } from "../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";
// The sign-in page's sentence where no account is made, which these pages cannot import either: held word for word below.
import { closedWords as signInPageSays } from "../../../../user/Supervisor/ui/src/sign-in/new-here.ts";

test("each way the provider can send the visitor back has its words; an unknown one a plain line", () => {
    assert.equal(providerErrorWords("other-browser"), "This sign-up was started in another browser; start again here.");
    assert.match(providerErrorWords("has-account"), /has an account already\. Log in with its username/);
    assert.match(providerErrorWords("cancelled"), /cancelled/);
    assert.match(providerErrorWords("timeout"), /too long/);
    // The provider answered and said no: not a time-out, and not the visitor's doing.
    assert.equal(providerErrorWords("refused"), "The sign-in provider refused this request. The operator's provider settings may be wrong.");
    assert.equal(providerErrorWords("closed"), "This host is not giving invitations right now.");
    assert.equal(providerErrorWords("limit-identity"), "You have been given as many invitations as one sign-in gets for now. Come back later.");
    assert.equal(providerErrorWords("limit-all"), "This host has given out all the invitations it gives for now. Come back later.");
    for (const other of ["", "something-new", "<b>x</b>", undefined, "constructor", "toString"]) assert.equal(providerErrorWords(other), "That sign-in did not complete. Try again.");
});

test("a sign-up that could not be begun: closed, an unknown provider, and anything else", () => {
    // Closed between the page's question and the press: the sentence that says whom to ask, the sign-in page's own.
    // (The fault: "Ask someone who has an account to invite you", where nobody who has one can.)
    assert.equal(beginErrorWords(403, "x", "net.example"), "To get an account on net.example, ask its administrator.");
    assert.equal(beginErrorWords(403, "x", "net.example"), signInPageSays("net.example"));
    assert.match(beginErrorWords(404, "x", "n"), /no longer offered/);
    assert.equal(beginErrorWords(500, "The service's own words", "n"), "The service's own words");
    assert.equal(beginErrorWords(500, undefined, "n"), "Something went wrong. Try again.");
});

test("an invitation that was not made: the service's words for what it knows, a plain line otherwise", () => {
    // A limit the operator set, an identity that has its account, a network that was slow: the service's own words.
    for (const code of ["limit-day", "limit-total", "limit-identity", "has-account", "not-confirmed", "closed", "not-verified"])
        assert.equal(inviteErrorWords(code, "The service's own words.", "n"), "The service's own words.");
    assert.equal(inviteErrorWords("other-browser", "x", "n"), providerErrorWords("other-browser"));
    assert.equal(inviteErrorWords("ticket-expired", "x", "n"), "This sign-up ran out of time. Start again.");
    assert.equal(inviteErrorWords("ticket-unknown", "x", "n"), "This sign-up ran out of time. Start again.");
    // The network could not be reached: said as it is.
    assert.equal(inviteErrorWords(undefined, "Could not reach the network. Try again.", "n"), "Could not reach the network. Try again.");
    // A code nobody listed, words with no code, no words: one plain line that names the network.
    for (const [code, said] of [["something-new", "<b>x</b>"], [undefined, "abort: internal"], ["limit-day", ""], ["constructor", "x"]])
        assert.equal(inviteErrorWords(code, said, "net.example"), "net.example could not make your invitation. Try again.");
});

// A REQUEST THAT FAILED. A run of the service that aborts is answered by the
// node: status 500 and the refusal as JSON (doc/consensus/host-api.md,
// section 16); an older node sends the words as text. The service's own
// errors keep their status and their `{"error", "code"}`.
const hex = (text) => Buffer.from(text).toString("hex");
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("the ticket is not known here")}"},"text":"the ticket is not known here"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;
const OWN = `{"error":"This sign-up was started in another browser.","code":"other-browser"}`;

const asked = async (status, body) => {
    const real = globalThis.fetch;
    globalThis.fetch = async () => new Response(body, { status });
    try {
        return await api("/ticket/info", { ticket: "t" }).then(
            (said) => ({ said }),
            (e) => ({ message: e.message, status: e.status, code: e.code }),
        );
    } finally {
        globalThis.fetch = real;
    }
};

test("a run that failed: the page is given the refusal's plain words", async () => {
    // (a) the service's abort, (b) the node's cause with its words
    assert.deepEqual(await asked(500, ABORT), { message: "the ticket is not known here", status: 500, code: undefined });
    assert.deepEqual(await asked(500, TIMED_OUT), { message: "transaction timed out", status: 500, code: undefined });
    // (c) an older node: the words as text; a page of HTML is not words
    assert.deepEqual(await asked(500, "the ticket is not known here\n"), { message: "the ticket is not known here", status: 500, code: undefined });
    assert.equal((await asked(500, "<html>Bad gateway</html>")).message, "Something went wrong. Try again.");
    assert.equal((await asked(500, "")).message, "Something went wrong. Try again.");
    // The node's cause with no words, and JSON of another form: the plain line.
    assert.equal((await asked(500, TIMED_OUT.replace("transaction timed out", ""))).message, "Something went wrong. Try again.");
    assert.equal((await asked(500, "{}")).message, "Something went wrong. Try again.");
});

test("the service's own errors are read as before: its words, its code and its status", async () => {
    // (d)
    assert.deepEqual(await asked(403, OWN), { message: "This sign-up was started in another browser.", status: 403, code: "other-browser" });
    assert.deepEqual(await asked(410, `{"error":"expired"}`), { message: "expired", status: 410, code: undefined });
    assert.deepEqual(await asked(404, "not found"), { message: "Something went wrong. Try again.", status: 404, code: undefined });
    // The refusal's form under another status is not a refusal.
    assert.equal((await asked(400, ABORT)).message, "Something went wrong. Try again.");
    // What the pages then show for it (how.js, name.js) is theirs: the status decides before the words.
    assert.equal(beginErrorWords(403, "This sign-up was started in another browser.", "net.example"), "To get an account on net.example, ask its administrator.");
    assert.equal(beginErrorWords(500, (await asked(500, ABORT)).message, "n"), "the ticket is not known here");
    // An answer that is fine is the JSON it holds; one that is not JSON is nothing.
    assert.deepEqual(await asked(200, `{"ticket":"t"}`), { said: { ticket: "t" } });
    assert.deepEqual(await asked(200, "ok"), { said: {} });
});

test("the words are the library's reader's words for a refusal", () => {
    for (const body of [ABORT, TIMED_OUT, "the ticket is not known here\n"]) assert.equal(failedWords(500, body).words, failedAnswer(500, body).words, body);
});

test("the page offers an account only where the host says it is inviting and has a way to offer", () => {
    const way = { name: "dev", label: "Development sign-in" };
    assert.equal(createsAccounts({ open: true, providers: [way], inviter: "signup", gift: "100" }), true);
    // What a node says whose operator has not opened sign-up there (a node that joined a network).
    // (The fault: "Create an account" offered by a host that cannot make one.)
    assert.equal(createsAccounts({ open: false, providers: [], inviter: "signup", gift: "100" }), false);
    // Inviting, with no way set up; ways listed by a host that is not inviting; and what is not an answer
    assert.equal(createsAccounts({ open: true, providers: [] }), false);
    assert.equal(createsAccounts({ open: false, providers: [way] }), false);
    for (const not of [undefined, null, {}, [], "open", { open: "true", providers: [way] }, { open: 1, providers: [way] }, { open: true }, { open: true, providers: "dev" }, { open: true, providers: [{ name: "dev" }] }, { open: true, providers: [null] }])
        assert.equal(createsAccounts(not), false, JSON.stringify(not));
});

test("where no account is created the page says so in its heading, and under it whom to ask: the sign-in page's sentence, word for word", () => {
    const words = noAccountsWords("The B Network");
    assert.equal(words.title, "This host does not create accounts");
    // One sentence, with the network's name in it, and nothing of how accounts are made.
    assert.equal(words.lede, "To get an account on The B Network, ask its administrator.");
    // The sign-in page's own (packages/user/Supervisor/ui/src/sign-in/new-here.ts, `closedWords`), whatever the name.
    for (const network of ["The B Network", "b.example", "net"]) assert.equal(noAccountsWords(network).lede, signInPageSays(network), network);
    // (The fault: an invitation spoken of where none can be had, "ask someone who has one to invite you".)
    assert.doesNotMatch(`${words.title} ${words.lede}`, /invit/i);
    // (The fault: the words of a host that does create them.)
    assert.doesNotMatch(`${words.title} ${words.lede}`, /Create an account/);
});

test("where the host says why it makes no account now, the page has that sentence; where it says none, nothing", () => {
    const why = "Sign-up by invitation is closed: this host has no campaign set to issue invitations for.";
    assert.equal(whyClosedWords({ open: false, providers: [], why }), why);
    assert.equal(whyClosedWords({ open: false, why: `  ${why}\n` }), why);
    for (const none of [undefined, null, "closed", {}, { why: "" }, { why: "   " }, { why: 7 }, { why: null }, { why: ["x"] }, { why: "x".repeat(301) }])
        assert.equal(whyClosedWords(none), undefined, JSON.stringify(none));
});

test("the line under the heading names the network's host, not this service's own address", () => {
    // (The fault: "x-signup.<host>", which is plumbing, said to a visitor.)
    assert.equal(hostLine("b.example"), "The sign-up service of b.example");
    assert.doesNotMatch(hostLine("b.example"), /x-signup/);
});
