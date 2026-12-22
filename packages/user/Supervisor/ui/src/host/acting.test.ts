import { describe, expect, it } from "vitest";

import { accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { actingOf, hostKey, keysRefusal, mayBeTold, readOf, stackVerdict, failedBy, answeredNo, nodeAnswered, legacySaid, vaultNamed, vaultRefusal, toldAs, whereItGoes } from "./acting";

const acting = actingOf("alice", ["larimerllc"], ["auth-sig", "auth-multi"])!;
const deep = actingOf("alice", ["larimerllc", "tradeunion"], ["auth-sig", "auth-multi", "union-vote"])!;
const carried = (app: string) => ({ app, shell: "home" });

describe("who an app's plugin is told it runs as, while a role is in use", () => {
    it("an app the dock shows is told the role account, never the person", () => {
        // THE FAULT THIS HOLDS: an app plugin told the person while a role is in use.
        expect(toldAs(acting, "alice", carried("tokens"))).toBe("larimerllc");
    });
    it("no role in use: told the account it is entered as", () => {
        expect(toldAs(undefined, "alice", carried("tokens"))).toBeUndefined();
    });
    it("the auth services of the accounts on the stack learn the person", () => {
        expect(toldAs(acting, "alice", carried("auth-multi"))).toBeUndefined();
        expect(toldAs(acting, "alice", carried("auth-sig"))).toBeUndefined();
    });
    it("the auth service of another account (on no account of the stack) is an app like any other: told the role, not the person", () => {
        // THE FAULT THIS HOLDS: an auth plugin of another account told the person.
        expect(toldAs(acting, "alice", carried("union-vote"))).toBe("larimerllc");
    });
    it("the dock's own plugin, the terminal page and a page outside the dock are told the person", () => {
        expect(toldAs(acting, "alice", { app: "home" })).toBeUndefined();
        expect(toldAs(acting, "alice", carried("home"))).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens", shell: "home", terminal: true })).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens" })).toBeUndefined();
        expect(toldAs(acting, "alice", { app: "tokens", shell: "x-term" })).toBeUndefined();
    });
    it("a role said for another person than the one the page is entered as tells nothing", () => {
        expect(toldAs(acting, "bob", carried("tokens"))).toBeUndefined();
        expect(toldAs(acting, "", carried("tokens"))).toBeUndefined();
    });
    it("the auth service of a deeper rung is told the rung directly below it, never the person", () => {
        // alice > larimerllc > tradeunion. THE FAULT THIS HOLDS: the union's page is told the person.
        expect(toldAs(deep, "alice", carried("union-vote"))).toBe("larimerllc");
        // (The first account's own service is told the person; an ordinary app the account in use.)
        expect(toldAs(deep, "alice", carried("auth-multi"))).toBeUndefined();
        expect(toldAs(deep, "alice", carried("tokens"))).toBe("tradeunion");
    });
    it("a service that is the own one of several rungs: the deepest counts", () => {
        const twice = actingOf("alice", ["llc-one", "llc-two"], ["auth-sig", "auth-multi", "auth-multi"])!;
        expect(toldAs(twice, "alice", carried("auth-multi"))).toBe("llc-one");
    });
    it("a stack and its services are read strictly", () => {
        expect(actingOf("alice", ["alice"], ["auth-sig", "auth-sig"])).toBeUndefined();
        expect(actingOf("alice", ["Not A Name"], ["auth-sig", "auth-multi"])).toBeUndefined();
        expect(actingOf("alice", ["larimerllc"], ["auth-sig"])).toBeUndefined();
        expect(actingOf("alice", ["larimerllc"], ["auth-sig", 7])).toBeUndefined();
        expect(actingOf("alice", [], ["auth-sig"])).toBeUndefined();
        expect(actingOf("alice", undefined, [])).toBeUndefined();
    });
    it("the level each rung was confirmed at is kept with the role, read strictly: one for each rung, or none at all", () => {
        expect(actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["approve", "view"])?.levels).toEqual(["approve", "view"]);
        // (A word that is no level is none; a list that is not one for each rung is no list.)
        expect(actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["approve", "owner"])?.levels).toEqual(["approve", undefined]);
        expect(actingOf("alice", ["shop-2026", "union"], ["auth-sig", "auth-delg", "auth-multi"], ["approve"])?.levels).toEqual([undefined, undefined]);
        expect(actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"], ["approve", "approve"])?.levels).toEqual([undefined]);
        expect(actingOf("alice", ["shop-2026"], ["auth-sig", "auth-delg"])?.levels).toEqual([undefined]);
    });
    it("a host for a role is another host than the person's", () => {
        expect(hostKey("alice", undefined)).toBe("alice");
        expect(hostKey("alice", "larimerllc")).not.toBe(hostKey("alice", undefined));
        expect(hostKey("alice", "larimerllc")).not.toBe(hostKey("larimerllc", undefined));
    });
    it("the level bound: told only with at least View at every step of the stack", () => {
        expect(mayBeTold(["approve"])).toBe(true);
        expect(mayBeTold(["view", "propose"])).toBe(true);
        // THE FAULT THIS HOLDS: a role told to an app although its auth service says the person has no level there.
        expect(mayBeTold(["none"])).toBe(false);
        expect(mayBeTold(["approve", "none"])).toBe(false);
        expect(mayBeTold([undefined])).toBe(false);
        expect(mayBeTold([])).toBe(false);
    });
    it("what a plugin made as a role goes to the dock's unwinding or nowhere: never to the person's key", () => {
        expect(whereItGoes(false, false)).toBe("sign");
        expect(whereItGoes(false, undefined)).toBe("sign");
        expect(whereItGoes(true, true)).toBe("dock");
        // THE FAULT THIS HOLDS: a transaction a plugin made as the role, signed with the person's key.
        expect(whereItGoes(true, false)).toBe("nothing");
        expect(whereItGoes(true, undefined)).toBe("nothing");
        // (A page from before the role was entered: its plugin named the person; the dock would send it as the role.)
        expect(whereItGoes(false, true)).toBe("nothing");
    });
});

describe("who a legacy plugin is answered is signed in, while a role is in use", () => {
    const told = { as: "larimerllc" };
    it("a plugin that asks the host is answered the account its page is told, never the person", () => {
        // THE FAULT THIS HOLDS: a legacy plugin in a role told the person (the accounts plugin run, which reads the
        // person from its own records).
        expect(legacySaid("union-vote", told, "api", "get-current-user")).toEqual({ do: "answer", value: "larimerllc" });
        // (An app's plugin that asks through the accounts app's plugin is answered the same.)
        expect(legacySaid("accounts", told, "api", "get-current-user")).toEqual({ do: "answer", value: "larimerllc" });
        expect(legacySaid("union-vote", told, "active-app", "get-connected-accounts")).toEqual({ do: "answer", value: ["larimerllc"] });
    });
    it("the supervisor's own reads keep meaning the person: who signs, whose token, whose session", () => {
        expect(legacySaid("supervisor", told, "api", "get-current-user")).toEqual({ do: "run" });
        // (The host's own plugins pick whose token a plugin's query bears: the person's, in a role too.)
        expect(legacySaid("host", told, "api", "get-current-user")).toEqual({ do: "run" });
        // (The transaction's own machinery asks who signs: the person; a captured transaction is stopped before that.)
        expect(legacySaid("transact", told, "api", "get-current-user")).toEqual({ do: "run" });
    });
    it("THE DOCK'S OWN SEND AS AN ACCOUNT THE PERSON ENTERED: the transaction's own plugin, and no other caller, is answered that account", () => {
        expect(legacySaid("transact", undefined, "api", "get-current-user", "shop-2026")).toEqual({ do: "answer", value: "shop-2026" });
        // (Whose token a request bears, and the supervisor's own reads, stay the person's in that call too.)
        expect(legacySaid("host", undefined, "api", "get-current-user", "shop-2026")).toEqual({ do: "run" });
        expect(legacySaid("supervisor", undefined, "api", "get-current-user", "shop-2026")).toEqual({ do: "run" });
        // (An auth plugin asked for the claim in that call is not told anybody: it is handed the account by name.)
        expect(legacySaid("auth-delg", undefined, "api", "get-current-user", "shop-2026")).toEqual({ do: "run" });
        // (Only who is signed in: nothing of the person's session is changed or listed under the account's name.)
        expect(legacySaid("transact", undefined, "active-app", "get-connected-accounts", "shop-2026")).toEqual({ do: "run" });
        // (No such send: the person, as ever, whatever the page of the call is told.)
        expect(legacySaid("transact", told, "api", "get-current-user", undefined)).toEqual({ do: "run" });
    });
    it("no role for this call: the accounts plugin answers as ever", () => {
        expect(legacySaid("union-vote", undefined, "api", "get-current-user")).toEqual({ do: "run" });
        expect(legacySaid("union-vote", undefined, "active-app", "login")).toEqual({ do: "run" });
    });
    it("rather nothing than the person: a role with no account named, and whatever changes or lists the person's session", () => {
        expect(legacySaid("union-vote", { as: undefined }, "api", "get-current-user")).toMatchObject({ do: "refuse" });
        expect(legacySaid("union-vote", told, "active-app", "login")).toMatchObject({ do: "refuse" });
        expect(legacySaid("union-vote", told, "active-app", "connect-account")).toMatchObject({ do: "refuse" });
        // (`admin` is the accounts plugin's own to gate: it answers only the network's privileged plugins.)
        expect(legacySaid("accounts", told, "admin", "get-connected-accounts")).toEqual({ do: "run" });
        expect(legacySaid("union-vote", told, "api", "is-logged-in")).toEqual({ do: "run" });
    });
});

describe("whose vault an app is told it is", () => {
    const page = "https://vault.example/?account=alice";
    it("IN A ROLE AN APP IS TOLD THE ACCOUNT IT IS TOLD, AND NO PAGE: never the person, nor the page whose address names them", () => {
        const named = vaultNamed("profiles", "alice", page, { as: "team" });
        expect(named).toEqual({ account: "team" });
        expect(JSON.stringify(named)).not.toContain("alice");
        expect(vaultNamed("profiles", "alice", page, { as: undefined })).toEqual({});
    });
    it("with no role the person and their page are told, and the supervisor's, the host's and the transaction's own are told them in a role too", () => {
        expect(vaultNamed("profiles", "alice", page, undefined)).toEqual({ account: "alice", page });
        for (const own of ["supervisor", "host", "transact"]) expect(vaultNamed(own, "alice", page, { as: "team" })).toEqual({ account: "alice", page });
    });
});

describe("the one rule of the person's keys in a role, by kind", () => {
    // FAULT CAUGHT: the rule lists what it refuses (a kind added later, or one nobody classified, is let through),
    // or the status is refused too, or it refuses where no role is in use.
    it("answers only the kind `status`; every other kind, one added later and one not classified at all included, is refused in the words", () => {
        for (const kind of ["uses the person's secrets", "sign", "a-kind-added-later", "", undefined, null, 0, "Status", "status "])
            expect(keysRefusal(kind, { as: "team" }), String(kind)).toBe("Keys are not available while acting as team");
        expect(keysRefusal("sign", { as: undefined })).toBe("Keys are not available while acting as another account");
        expect(keysRefusal("status", { as: "team" })).toBeUndefined();
        for (const kind of ["status", "sign", undefined]) expect(keysRefusal(kind, undefined)).toBeUndefined();
    });
});

describe("the vault for an app in a role", () => {
    const ops = ["public-key", "extended-public", "sign", "export-ticket", "import-ticket", "list-imported", "create-erasable", "list-erasable", "destroy-ticket", "derive-secret"];
    it("EVERY OPERATION THAT READS OR USES THE PERSON'S SECRETS IS REFUSED IN PLAIN WORDS, and only the status is asked", () => {
        for (const op of ops) expect(vaultRefusal("profiles", op, { as: "team" })).toBe("Keys are not available while acting as team");
        expect(vaultRefusal("profiles", "an-operation-added-later", { as: "team" })).toBeDefined();
        expect(vaultRefusal("profiles", "derive-secret", { as: undefined })).toBe("Keys are not available while acting as another account");
        expect(vaultRefusal("profiles", "status", { as: "team" })).toBeUndefined();
    });
    it("with no role nothing is refused, nor for the supervisor's, the host's and the transaction's own callers", () => {
        for (const op of [...ops, "status"]) expect(vaultRefusal("profiles", op, undefined)).toBeUndefined();
        for (const own of ["supervisor", "host", "transact"]) expect(vaultRefusal(own, "sign", { as: "team" })).toBeUndefined();
    });
});


describe("why a stack is not confirmed, as a code: could not be read, or read and it does not say the person may (stackVerdict)", () => {
    const read = <T>(value: T) => ({ read: value });
    const failed = { failed: true as const };
    const rung = (service: string, level: string | undefined) => read({ service, level });
    it("EVERY READ ANSWERED and every level at least View: confirmed", () => {
        expect(stackVerdict(read("auth-sig"), [rung("auth-multi", "approve"), rung("union-vote", "view")])).toBeUndefined();
    });
    it("A READ FAILED (the node did not answer, a plugin could not be run): UNREAD, never a refusal", () => {
        expect(stackVerdict(read("auth-sig"), [failed])?.code).toBe("unread");
        expect(stackVerdict(failed, [rung("auth-multi", "approve")])?.code).toBe("unread");
        expect(stackVerdict(read("auth-sig"), [rung("auth-multi", "approve"), failed])?.code).toBe("unread");
        expect(stackVerdict(failed, [failed, failed])?.code).toBe("unread");
    });
    it("IT WAS READ AND DOES NOT SAY THE PERSON MAY: REFUSED (a level below View, no level, no such account, no service)", () => {
        expect(stackVerdict(read("auth-sig"), [rung("auth-multi", "none")])?.code).toBe("refused");
        expect(stackVerdict(read("auth-sig"), [rung("auth-multi", undefined)])?.code).toBe("refused");
        expect(stackVerdict(read("auth-sig"), [read(undefined)])?.code).toBe("refused");
        expect(stackVerdict(read(undefined), [rung("auth-multi", "approve")])?.code).toBe("refused");
        expect(stackVerdict(read("auth-sig"), [])?.code).toBe("refused");
    });
    it("A REFUSAL THAT WAS READ COUNTS BEFORE A READ THAT FAILED: one rung says none, another could not be read", () => {
        expect(stackVerdict(read("auth-sig"), [failed, rung("union-vote", "none")])?.code).toBe("refused");
        expect(stackVerdict(failed, [rung("auth-multi", "none")])?.code).toBe("refused");
    });
    it("readOf: an asking that fails is a failed read; one that answers nothing is an answer", async () => {
        expect(await readOf(Promise.reject(new Error("the node did not answer")))).toEqual({ failed: true, why: ": the node did not answer" });
        expect(stackVerdict({ read: "auth-sig" }, [await readOf(Promise.reject(failedBy("no answer", "host")))])).toEqual({ code: "unread", message: "the sign-in service of an account on the way could not be read (host: no answer)" });
        expect(await readOf(Promise.resolve(undefined))).toEqual({ read: undefined });
        expect(await readOf(Promise.resolve("auth-sig"))).toEqual({ read: "auth-sig" });
    });
});

describe("a failed level: the service said no, or the read failed (answeredNo, nodeAnswered)", () => {
    it("A PLUGIN PRODUCED THE FAILURE AND THE NODE ANSWERED EVERY REQUEST: the service said no; that was read", () => {
        // (As seen on a chain: the query comes back with an error of the query, given on by the host's door.)
        expect(answeredNo(failedBy('Graphql query error: [{"message":"not authorized: a person is answered about itself"}]', "host", false))).toBe(true);
        expect(answeredNo(failedBy("this account answers only its members", "auth-multi", false))).toBe(true);
    });
    it("A REQUEST OF THE CALL WENT UNANSWERED: the read failed, whoever produced the failure", () => {
        expect(answeredNo(failedBy("Http request error: NetworkError", "host", true))).toBe(false);
        expect(answeredNo(failedBy("x", "auth-multi", true))).toBe(false);
    });
    it("NOBODY'S PLUGIN PRODUCED IT (it could not be loaded or run): the read failed", () => {
        expect(answeredNo(failedBy("the plugin could not be loaded", undefined, false))).toBe(false);
        expect(answeredNo(new Error("x"))).toBe(false);
        expect(answeredNo(undefined)).toBe(false);
    });
    it("THE NODE ANSWERED: any status it sent, its refusals among them; not where nothing came back or it could not be reached", () => {
        for (const status of [200, 400, 401, 403, 404, 500]) expect(nodeAnswered(status)).toBe(true);
        for (const status of [undefined, 0, 502, 503, 504]) expect(nodeAnswered(status)).toBe(false);
    });
});

// NAMES, BY THE TREE'S SHARED RULES (gofractally/psibase#2845). An account's name may begin with a digit (a bought
// name); a service's is held to an app's. The two kinds of name a person may be signed in under: one whose number
// reads back as the name, and one whose number is a hash of it (#2608). A name of the longest an account's may be.
const READABLE = "4you";
const HASHED = "2fast4u-9";
const LONGEST = "4bcdefghijklmnopqrstuvwx";
const LONGEST_APP = "abcdefghijklmnopqrstuvwx";
const isHashed = (name: string) => accountNumber(name) >= 1n << 63n;
if (isHashed(READABLE) || !isHashed(HASHED) || LONGEST.length !== 24 || LONGEST_APP.length !== 24) throw new Error("the names these tests use are not of the kinds they say");

describe("names in a role, by the tree's shared rules (#2845)", () => {
    for (const person of [READABLE, HASHED, LONGEST])
        it(`a person whose name begins with a digit could not act in a role ("not a role the host can read"): ${person} (${isHashed(person) ? "hashed" : "readable"}) is read as a letter-leading person is, and the app is told the role`, () => {
            const letter = actingOf("alice", ["larimerllc", "tradeunion"], ["auth-sig", "auth-multi", "union-vote"])!;
            const read = actingOf(person, ["larimerllc", "tradeunion"], ["auth-sig", "auth-multi", "union-vote"]);
            expect(read).toEqual({ ...letter, person });
            expect(toldAs(read, person, carried("tokens"))).toBe("tradeunion");
            // (And the service of a deeper rung is told the rung below it, never the person.)
            expect(toldAs(read, person, carried("union-vote"))).toBe("larimerllc");
        });
    for (const account of [READABLE, HASHED, LONGEST])
        it(`a shared account whose name begins with a digit could not be acted as: ${account} is a rung like any other, first or deeper`, () => {
            // (No level was said for the rung: none is kept, and it is read as, never signed as. roles-wire.ts `whyNotSent`)
            expect(actingOf("alice", [account], ["auth-sig", "auth-multi"])).toEqual({ person: "alice", account, stack: [account], auth: ["auth-sig", "auth-multi"], levels: [undefined] });
            const deeper = actingOf("alice", [account, "tradeunion"], ["auth-sig", "auth-multi", "union-vote"]);
            expect(deeper?.stack).toEqual([account, "tradeunion"]);
            // (The union's own service is told the rung below it: the digit-leading account.)
            expect(toldAs(deeper, "alice", carried("union-vote"))).toBe(account);
        });
    it("what is no account's name was taken for a person or a rung: a hyphen at its end, two hyphens together; and more than 24 characters or none is neither", () => {
        for (const not of ["larimer-", "larimer--llc", "a".repeat(25), ""]) {
            expect(actingOf(not, ["larimerllc"], ["auth-sig", "auth-multi"]), `person ${not}`).toBeUndefined();
            expect(actingOf("alice", [not], ["auth-sig", "auth-multi"]), `rung ${not}`).toBeUndefined();
        }
        // (What is not text is no rung, though its text would spell a name: a number does, now that a name may begin with a digit.)
        expect(actingOf("alice", [7], ["auth-sig", "auth-multi"])).toBeUndefined();
    });
    it("an auth service is held to an app's name (its plugin is asked, its page is at its address): a hyphen at its end or two together was taken for one; a digit first, more than 24 characters or none is not one, as before", () => {
        for (const not of ["auth-", "auth--multi", "4auth", "a".repeat(25), ""]) {
            expect(actingOf("alice", ["larimerllc"], [not, "auth-multi"]), `the person's ${not}`).toBeUndefined();
            expect(actingOf("alice", ["larimerllc"], ["auth-sig", not]), `the rung's ${not}`).toBeUndefined();
        }
        // (What is not text is no service, though its text would spell a name.)
        expect(actingOf("alice", ["larimerllc"], ["auth-sig", null])).toBeUndefined();
        // (A service of the longest name an app may have is one.)
        expect(actingOf("alice", ["larimerllc"], [LONGEST_APP, LONGEST_APP])?.auth).toEqual([LONGEST_APP, LONGEST_APP]);
    });
});
