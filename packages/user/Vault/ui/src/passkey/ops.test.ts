// @vitest-environment node
// What the vault's frame does for the sign-in page (ops.ts `passkeyOp`): the names a request gives.
import { describe, expect, it, vi } from "vitest";

// (A frame that sees the vault's own page's storage signs nothing for `pk/enter-as` and answers `{}`: what is left of
// the request is then the reading of its two names, which is what is held here. Nothing of a browser is needed.)
vi.mock("../store", () => ({ seesOwnPage: async () => true }));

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
