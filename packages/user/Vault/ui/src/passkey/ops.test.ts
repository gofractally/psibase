// @vitest-environment node
// What the vault's frame does for the sign-in page (ops.ts `passkeyOp`): the names a request gives.
import { afterEach, describe, expect, it, vi } from "vitest";

// (A frame that sees the vault's own page's storage signs nothing for `pk/enter-as` and answers `{}`: what is left of
// the request is then the reading of its two names, which is what is held here. Nothing of a browser is needed.)
vi.mock("../store", () => ({ seesOwnPage: async () => true }));

import { readChosen } from "../enter/chosen";
import { passkeyOp } from "./ops";

// AN APP'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845; packages/shared-ui/lib/account-form.ts
// `appNamePattern`): a letter first. An account's may begin with a digit.
const LONGEST_APP = "abcdefghijklmnopqrstuvwx";
const enterAs = (app: string, account: string) => passkeyOp({ op: "pk/enter-as", app, account, request: "" });
const refused = { code: "invalid-input", message: "not an app and an account" };

describe("entering an app as an account from the sign-in page's frame (`pk/enter-as`): the two names", () => {
    it("what is no app's name was taken for the app (a name that begins with a digit) and the request went on: it is refused, as a hyphen at its end, two together, more than 24 characters or none is; an app of the longest name goes on, for an account whose name begins with a digit as for any other; what is no account's name does not", async () => {
        for (const app of ["4you", "tokens-", "to--kens", `${LONGEST_APP}y`, ""]) await expect(enterAs(app, "alice"), app).rejects.toMatchObject(refused);
        for (const account of ["alice", "4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) expect(await enterAs(LONGEST_APP, account), account).toEqual({});
        for (const account of ["alice-", "al--ice", "a".repeat(25), ""]) await expect(enterAs("tokens", account), account).rejects.toMatchObject(refused);
    });
});

describe("the sign-in page's word that ITS record has an app entered as an account, where it goes on by itself (`pk/entered`; gofractally/psibase#3208)", () => {
    afterEach(() => vi.unstubAllGlobals());
    /** The node, taking whatever is left with it. */
    const node = () => {
        const asked: { what: string; body: string }[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            asked.push({ what: `${init.method} ${url}`, body: String(init.body) });
            return new Response(null, { status: 204 });
        });
        return asked;
    };
    it("is left with the node for the vault's own page under its OWN slot, never the one a press is noted under, and says that app and that account; the sign-in page is answered the note's own mark, and nothing else", async () => {
        const asked = node();
        const answer = (await passkeyOp({ op: "pk/entered", app: "tokens", account: "4you" })) as { mark?: unknown };
        expect(asked.map((a) => a.what)).toEqual(["PUT /common/transit/entered"]);
        expect(readChosen(asked[0].body)).toMatchObject({ app: "tokens", account: "4you" });
        const left = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(asked[0].body.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)))) as { mark?: unknown };
        expect(left.mark).toMatch(/^[A-Za-z0-9_-]{22}$/);
        expect(answer).toEqual({ mark: left.mark });
    });
    it("what is no app's name or no account's name is refused, and nothing is left", async () => {
        const asked = node();
        for (const [app, account] of [
            ["4you", "alice"],
            ["tokens-", "alice"],
            ["tokens", "alice-"],
            ["tokens", ""],
        ])
            await expect(passkeyOp({ op: "pk/entered", app, account }), `${app} ${account}`).rejects.toThrow("not an app and an account");
        expect(asked).toEqual([]);
    });
});
