// The approval page's pure pieces: what its address names, what it says of
// a request, and the amount the person gives.
import { describe, expect, it } from "vitest";

import { alsoWords, answeredWords, asked, asksWords, buttonWords, chosen, givenBy, meaningWords, siteOf, startAmount } from "./approve";
import type { GrantRequest } from "./plugin";

const request = (with_: Partial<GrantRequest> = {}): GrantRequest => ({
    id: "r1", app: "shop", origin: "shop", bytes: 65536, tier: 0, used: 0, adding: false, ...with_,
});
const said = (words: (string | { account: string })[]) =>
    words.map((word) => (typeof word === "string" ? word : `@${word.account}`)).join("");

describe("the approval page's address", () => {
    it("names the request and the account it was made as", () => {
        expect(asked("?request=ab_C-9&user=alice")).toEqual({ id: "ab_C-9", hinted: "alice" });
        expect(asked("?user=alice&request=7")).toEqual({ id: "7", hinted: "alice" });
    });
    it("takes only an id in the form of one, and only an account's name", () => {
        expect(asked("")).toEqual({ id: undefined, hinted: undefined });
        expect(asked("?request=")).toEqual({ id: undefined, hinted: undefined });
        expect(asked("?request=a/b&user=alice")).toEqual({ id: undefined, hinted: "alice" });
        expect(asked("?request=<script>&user=Alice")).toEqual({ id: undefined, hinted: undefined });
        expect(asked(`?request=${"a".repeat(65)}`).id).toBeUndefined();
        expect(asked(`?request=${"a".repeat(64)}`).id).toBe("a".repeat(64));
        expect(asked("?request=r1&user=9lives").hinted).toBe("9lives");
        expect(asked("?request=r1&user=a-very-long-account-name").hinted).toBe("a-very-long-account-name");
        expect(asked("?request=r1&user=a-very-long-account-name1").hinted).toBeUndefined();
    });
});

describe("what the approval page says", () => {
    it("asks for the app, by name", () => {
        expect(asksWords(request())).toEqual([{ account: "shop" }, " wants to keep files in your files."]);
    });
    it("says how much is asked for, where, and who pays", () => {
        expect(`${said(asksWords(request()))} ${meaningWords(request())}`).toBe(
            "@shop wants to keep files in your files. It asks for up to 64.0 KB of your files. It can read and write only its own folder, apps/shop, within that amount; you pay for what it stores as for your own files. You can change or stop this in Files at any time.",
        );
        expect(meaningWords(request({ app: "notes", bytes: "5242880" }))).toContain("up to 5.0 MB of your files");
        expect(meaningWords(request({ app: "notes" }))).toContain("apps/notes,");
    });
    it("adds what the folder holds already and whose page asked, only where there is something to say", () => {
        expect(alsoWords(request())).toEqual([]);
        expect(said(alsoWords(request({ used: 2048 })))).toBe("Its folder holds 2.0 KB now. ");
        expect(said(alsoWords(request({ origin: "market" })))).toBe("It asked while you were using @market.");
        expect(said(alsoWords(request({ origin: "market", used: "2048" })))).toBe(
            "Its folder holds 2.0 KB now. It asked while you were using @market.",
        );
        expect(alsoWords(request({ origin: "" }))).toEqual([]);
    });
    it("says what was answered", () => {
        const yes = answeredWords("shop", true, 131072);
        expect(yes.title).toBe("Allowed");
        expect(said(yes.text)).toBe("@shop may keep up to 128 KB in your files. You can change or stop this in Files.");
        const no = answeredWords("shop", false, 0);
        expect(no.title).toBe("Not allowed");
        expect(said(no.text)).toBe("@shop keeps no files for you. You can change this in Files.");
    });
    it("knows the way back to the app that asked", () => {
        expect(siteOf("shop", { protocol: "https:", host: "ipfs.example.org" })).toBe("https://shop.example.org/");
        expect(siteOf("shop", { protocol: "http:", host: "ipfs.psibase.localhost:8180" })).toBe("http://shop.psibase.localhost:8180/");
    });
});

describe("the amount the person gives", () => {
    it("starts as what the app asked for, and at 1 KB at the least", () => {
        expect(startAmount(request())).toEqual({ amount: "64", unit: "KB" });
        expect(startAmount(request({ bytes: "1048576" }))).toEqual({ amount: "1", unit: "MB" });
        expect(startAmount(request({ bytes: 100 }))).toEqual({ amount: "1", unit: "KB" });
        expect(startAmount(request({ bytes: 0 }))).toEqual({ amount: "1", unit: "KB" });
        expect(startAmount(request({ bytes: 1025 }))).toEqual({ amount: "2", unit: "KB" });
    });
    it("is taken within 1 KB and 1 TB, and refused in plain words outside", () => {
        expect(chosen("64", "KB")).toEqual({ bytes: 65536 });
        expect(chosen("1", "KB")).toEqual({ bytes: 1024 });
        expect(chosen("0", "KB")).toEqual({ fault: "The least an app can be given is 1 KB." });
        expect(chosen("", "MB")).toEqual({ fault: "Give an amount." });
        expect(chosen("2000000", "MB")).toEqual({ fault: "The most an app can be given is 1 TB." });
    });
});

// gofractally/psibase#2624: the app store asks, for the app the person is adding. ONE question for the add and the grant.
describe("the one question of adding an app", () => {
    const adding = request({ id: "add-chat", app: "chat", origin: "appstore", bytes: 262144, adding: true });
    it("says the app and what it may keep in one line, and that a no adds nothing", () => {
        expect(said(asksWords(adding))).toBe("Add @chat? It may keep up to 256 KB in your files.");
        expect(meaningWords(adding)).toBe(
            "It can read and write only its own folder, apps/chat, within that amount; you pay for what it stores as for your own files. If you say no, the app is not added. You can change or stop this in Files at any time.",
        );
        expect(said(asksWords(request({ ...adding, bytes: "3145728" })))).toBe("Add @chat? It may keep up to 3.0 MB in your files.");
    });
    it("is answered by Add app or Don't add, and an app's own question by Allow or Don't allow", () => {
        expect(buttonWords(adding)).toEqual({ yes: "Add app", no: "Don't add" });
        expect(buttonWords(request())).toEqual({ yes: "Allow", no: "Don't allow" });
    });
    it("gives exactly what was shown, whatever is in the form; an app's own question gives what was typed", () => {
        expect(givenBy(adding, "", "KB")).toEqual({ bytes: 262144 });
        expect(givenBy(adding, "999", "MB")).toEqual({ bytes: 262144 });
        expect(givenBy(request({ ...adding, bytes: "3145728" }), "1", "KB")).toEqual({ bytes: 3145728 });
        expect(givenBy(request(), "128", "KB")).toEqual({ bytes: 131072 });
        expect(givenBy(request(), "", "KB")).toEqual({ fault: "Give an amount." });
    });
    it("says what became of it", () => {
        const yes = answeredWords("chat", true, 262144, true);
        expect(`${yes.title}: ${said(yes.text)}`).toBe("Adding it: @chat is added with up to 256 KB of your files. You can change or stop this in Files.");
        const no = answeredWords("chat", false, 0, true);
        expect(`${no.title}: ${said(no.text)}`).toBe("Not added: @chat was not added and keeps no files for you.");
    });
});
