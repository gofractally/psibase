// The log-in form reached by a link (login-link.ts): what is taken from the address.
import { describe, expect, it } from "vitest";

import { logInLink, logInWords } from "./login-link";

const of = (search: string) => logInLink(new URLSearchParams(search));

describe("the log-in form, reached by a link", () => {
    it("comes with the account's name in it where the address names one", () => {
        expect(of("app=home&path=%2F&step=account&intent=login&name=prod")).toEqual({ screen: true, name: "prod" });
        expect(of("step=account&intent=login&name=a-1b")).toEqual({ screen: true, name: "a-1b" });
    });

    it("is the form with nothing in it where the address names none, as from the accounts' own button", () => {
        expect(of("step=account&intent=login")).toEqual({ screen: true, name: "" });
        expect(of("step=account&intent=login&name=")).toEqual({ screen: true, name: "" });
    });

    it("takes nothing that is not an account's name to the letter", () => {
        for (const bad of ["Prod", "pro d", "prod-", "a".repeat(25), "prod%0Aevil", "<b>x</b>", "prod&name=other", "@prod", "prod.evil"]) {
            expect(of(`step=account&intent=login&name=${bad}`), bad).toEqual({ screen: true, name: "" });
        }
    });

    it("is not asked for by a name alone, nor by another step or intent", () => {
        expect(of("name=prod")).toEqual({ screen: false, name: "" });
        expect(of("step=account&name=prod")).toEqual({ screen: false, name: "" });
        expect(of("step=account&intent=recover&name=prod")).toEqual({ screen: false, name: "" });
        expect(of("step=manage&intent=login&name=prod")).toEqual({ screen: false, name: "" });
    });

    it("says whose log-in it is, and offers the way back to the accounts only where there are accounts to go back to", () => {
        expect(logInWords("prod", false)).toEqual({ headline: "Log in as prod", lede: "Your passkey signs you in.", back: false });
        expect(logInWords("prod", true).back).toBe(true);
        expect(logInWords("", false)).toEqual({ headline: "Log in to another account", lede: "Enter its username. Its passkey signs you in.", back: true });
    });
});

// AN ACCOUNT'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845): it may begin with a digit (a
// bought name). One name that reads back from its number, one that is hashed (#2608), one of the longest.
describe("the name a log-in link carries, by the tree's shared rule for an account's name (#2845)", () => {
    it("a person whose name begins with a digit got the log-in form EMPTY from a link that names them (the admin page's, after the account was handed to their passkey), and had to type the name: the form comes with it; a hyphen at its end, two together or more than 24 characters is still no name", () => {
        for (const name of ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) expect(of(`step=account&intent=login&name=${name}`), name).toEqual({ screen: true, name });
        for (const bad of ["4you-", "4--you", "4".repeat(25)]) expect(of(`step=account&intent=login&name=${bad}`), bad).toEqual({ screen: true, name: "" });
    });
});
