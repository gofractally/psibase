import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec";
import { hostFault } from "../../../Supervisor/ui/src/host/outside";
import {
    ANSWER_HOLD_MS,
    type HostDeps,
    type HostOutcome,
    type HostQuestion,
    MAX_OWN_HOSTS,
    allowStep,
    claimantsOf,
    domainOf,
    hasHostForm,
    hasLine,
    inAnswerHold,
    hostLookUp,
    hostOf,
    hostVerdict,
    isContactHost,
    isHostDomain,
    isOutsideHost,
    lineHost,
    linesOf,
    mayBeAsked,
    nameOf,
    ownHosts,
    pressCounts,
    pressedNow,
    questionStep,
    readsOwnHosts,
    refusedLine,
    underRoot,
} from "./hosts-core";

const here = { protocol: "https:", host: "home.psinet.example" };

describe("a host, for an app in the dock", () => {
    it("is a host's domain, under the network's root or outside it (said apart by whole labels, for the question's words only)", () => {
        for (const inside of ["psinet.example", "psiber.psinet.example", "a.b.psinet.example"]) {
            expect(underRoot(inside, here), inside).toBe(true);
            expect(isHostDomain(inside), inside).toBe(true);
        }
        for (const outside of ["nordhost.example", "evil-psinet.example", "psinet.example.evil.com", "example.com"]) {
            expect(isHostDomain(outside), outside).toBe(true);
            expect(underRoot(outside, here), outside).toBe(false);
        }
        // What is not a registry domain is neither: nothing is asked or fetched for it.
        for (const not of ["psinet.example.", "nordhost.example:8443", "NORDHOST.example", "nordhost.example/x", "localhost", "a..b", "", 7, null, "nordhost.example@evil.com", "evil.com#.x"]) {
            expect(isHostDomain(not), String(not)).toBe(false);
        }
        // A port on the dock's own address is not part of the root.
        expect(underRoot("hosta.psihosts.localhost", { host: "home.psihosts.localhost:8840" })).toBe(true);
        expect(underRoot("hostb.localhost", { host: "home.psihosts.localhost:8840" })).toBe(false);
    });

    it("is refused per app and per host, by exact name: a REFUSED line of the supervisor's list, and nothing near it", () => {
        const no = { app: "ipfs", via: "ipfs", host: "nordhost.example", at: 5, refused: true as const };
        const lines = linesOf([no], "ipfs");
        expect(lines).toEqual([no]);
        expect(refusedLine(lines, "ipfs", "nordhost.example")).toBe(true);
        // Another app has no share in it; nor has a parent, a child or a look-alike of the domain.
        expect(refusedLine(lines, "chat", "nordhost.example")).toBe(false);
        for (const other of ["example", "a.nordhost.example", "nordhost.example.evil.com", "xnordhost.example"]) expect(refusedLine(lines, "ipfs", other), other).toBe(false);
        // Nor is another plugin's refused line the answer to the dock's question, which is about the app's own plugin.
        expect(refusedLine(linesOf([{ ...no, via: "bridge" }], "ipfs"), "ipfs", "nordhost.example")).toBe(false);
        // TAKEN BACK in Settings, the line is gone from the list: not refused.
        expect(refusedLine([], "ipfs", "nordhost.example")).toBe(false);
    });

    it("A REFUSED LINE IS NO ALLOWANCE, and an allowed one is no refusal", () => {
        const line = { app: "ipfs", via: "ipfs", host: "nordhost.example", at: 5 };
        const [refused, allowed] = [linesOf([{ ...line, refused: true }], "ipfs"), linesOf([line], "ipfs")];
        expect([hasLine(refused, "ipfs", "nordhost.example"), refusedLine(refused, "ipfs", "nordhost.example")]).toEqual([false, true]);
        expect([hasLine(allowed, "ipfs", "nordhost.example"), refusedLine(allowed, "ipfs", "nordhost.example")]).toEqual([true, false]);
    });

    it("\"Don't allow\" to the question about the person's FILES is the line that question writes, refused: `x-files.<domain>`", () => {
        const lines = linesOf([{ app: "ipfs", via: "ipfs", host: "x-files.nordhost.example", at: 5, refused: true }], "ipfs");
        expect([refusedLine(lines, "ipfs", "nordhost.example"), hasLine(lines, "ipfs", "nordhost.example")]).toEqual([true, false]);
        // (As for an allowance, a host of files has no port: it is no refusal of `<name>:<port>`.)
        expect(refusedLine(linesOf([{ app: "ipfs", via: "ipfs", host: "x-files.d.example:8443", at: 5, refused: true }], "ipfs"), "ipfs", "d.example:8443")).toBe(false);
    });

    it("a line is refused only where the supervisor's own `true` says so, and allowed only where it says nothing of it: anything else is no line", () => {
        const line = { app: "ipfs", via: "ipfs", host: "nordhost.example", at: 5 };
        expect(linesOf([{ ...line, refused: true }, { ...line, host: "a.example" }, { ...line, host: "b.example", refused: undefined }], "ipfs")).toEqual([{ ...line, refused: true }, { ...line, host: "a.example" }, { ...line, host: "b.example" }]);
        for (const not of [false, "true", 1, null, {}, "refused"]) expect(linesOf([{ ...line, refused: not }], "ipfs"), JSON.stringify(not)).toEqual([]);
    });

    it("is put to the person only after their press, for the app in front, and never again after a refusal", () => {
        const base = { allowed: false, refused: false, ask: true, inFront: true, busy: false, pressed: true };
        // Everything in order: the registry is read next (what it says decides the words of the question: `hostVerdict`).
        expect(allowStep(base)).toBe("look-up");
        // A PAGE'S SCRIPT WITH NO PRESS OF THE PERSON brings up nothing, however often it asks.
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, pressed: false })).toBe("no-press");
        // Not the app in front, no question wanted, or another question up: nothing.
        expect(allowStep({ ...base, inFront: false })).toBe("not-asked");
        expect(allowStep({ ...base, ask: false })).toBe("not-asked");
        expect(allowStep({ ...base, busy: true })).toBe("not-asked");
        // "DON'T ALLOW" IS REMEMBERED (`refused`: the list has that line refused, `refusedLine`): the app is not heard
        // on it again, however often it asks, with a press or without, in front or not.
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, refused: true })).toBe("refused-before");
        expect([allowStep({ ...base, refused: true, pressed: false }), allowStep({ ...base, refused: true, inFront: false }), allowStep({ ...base, refused: true, ask: false }), allowStep({ ...base, refused: true, busy: true })]).toEqual(["refused-before", "refused-before", "refused-before", "refused-before"]);
        // What has its line on the supervisor's list needs neither a press nor the app in front.
        expect(allowStep({ ...base, allowed: true, pressed: false, inFront: false, ask: false, busy: true })).toBe("allowed");
    });

    it("has its line on the supervisor's list: the app's own plugin, `x-files.<domain>`, and nothing near it", () => {
        expect(hostOf("nordhost.example")).toBe("x-files.nordhost.example");
        expect(domainOf("x-files.nordhost.example")).toBe("nordhost.example");
        for (const not of ["nordhost.example", "x-files.nordhost.example:8443", "x-files.localhost", "files.nordhost.example"]) expect(domainOf(not), not).toBeUndefined();
        const line = { app: "ipfs", via: "ipfs", host: "x-files.nordhost.example", at: 5 };
        // WHAT IS TAKEN OF THE SUPERVISOR'S ANSWER: lines of the app asked about, each of the form of one.
        const lines = linesOf([line, { ...line, app: "chat" }, { ...line, via: "bridge", host: "api.kumo.example" }, { ...line, host: 7 }, { ...line, at: "now" }, { ...line, via: "Not An Account" }, null, "x", { ...line, extra: 1 }], "ipfs");
        expect(lines).toEqual([line, { ...line, via: "bridge", host: "api.kumo.example" }, line]);
        for (const not of [undefined, null, "lines", { 0: line }, 7]) expect(linesOf(not, "ipfs")).toEqual([]);
        expect(hasLine(lines, "ipfs", "nordhost.example")).toBe(true);
        // Another app, another plugin's line, a parent, a child or a look-alike of the domain: no line.
        expect(hasLine(lines, "chat", "nordhost.example")).toBe(false);
        expect(hasLine(linesOf([{ ...line, via: "bridge" }], "ipfs"), "ipfs", "nordhost.example")).toBe(false);
        for (const other of ["example", "a.nordhost.example", "nordhost.example.evil.com", "xnordhost.example", "kumo.example"]) expect(hasLine(lines, "ipfs", other), other).toBe(false);
    });

    it("or the line of a server it may contact: the host exactly as written, and a port is part of it", () => {
        const line = (host: string) => ({ app: "wallet", via: "wallet", host, at: 5 });
        // `btc.example.org:8332` is on the list: that host and that port, and not the name alone nor another port.
        const ported = linesOf([line("btc.example.org:8332")], "wallet");
        expect(["btc.example.org:8332", "btc.example.org", "btc.example.org:8333"].map((host) => hasLine(ported, "wallet", host))).toEqual([true, false, false]);
        // And the other way round: the name alone on the list does not allow a port of it.
        const plain = linesOf([line("btc.example.org")], "wallet");
        expect(["btc.example.org", "btc.example.org:8332", "btc.example.org:443"].map((host) => hasLine(plain, "wallet", host))).toEqual([true, false, false]);
        // A host of files has no port: `x-files.<name>:<port>` on the list (the dock never wrote it) is no line for `<name>:<port>`.
        expect(hasLine(linesOf([line("x-files.d.example:8443")], "wallet"), "wallet", "d.example:8443")).toBe(false);
    });

    it("fails closed where the browser does not say the person pressed: no question, no host added", () => {
        expect(pressedNow({ userActivation: { isActive: true } })).toBe(true);
        // No `userActivation` at all (an older browser), none of it, or anything but the browser's own `true`.
        for (const nav of [undefined, null, {}, { userActivation: undefined }, { userActivation: null }, { userActivation: {} }, { userActivation: { isActive: false } }, { userActivation: { isActive: "true" } }, { userActivation: { isActive: 1 } }, { userActivation: { hasBeenActive: true } }])
            expect(pressedNow(nav as never), JSON.stringify(nav)).toBe(false);
        // And with no press nothing is asked, so nothing can be allowed: the registry is not even read. (No browser
        // is known by its name anywhere: what decides is what `navigator.userActivation` says, and only `true`.)
        const asked = (nav: unknown) => allowStep({ allowed: false, refused: false, ask: true, inFront: true, busy: false, pressed: pressedNow(nav as never) });
        expect(asked({ userActivation: undefined })).toBe("no-press");
        expect(asked({})).toBe("no-press");
        expect(asked({ userActivation: { isActive: 1 } })).toBe("no-press");
        expect(asked({ userActivation: { isActive: true } })).toBe("look-up");
    });

    it("names who registered the domain from the registry's answer; an answer that is not one is NOT nobody: it could not be read", () => {
        expect(claimantsOf(["nordhost"])).toEqual(["nordhost"]);
        expect(claimantsOf(["nordhost", "kumo-2", "nordhost"])).toEqual(["nordhost", "kumo-2"]);
        // NOBODY REGISTERED IT is the registry's own answer: an empty list.
        expect(claimantsOf([])).toEqual([]);
        // Not a list of account names (an error, markup, a number): never a name put on the bar, AND NEVER "nobody":
        // of a domain the dock could not ask about, a person is not told that nobody vouches for it.
        for (const not of [undefined, null, "nordhost", { 0: "nordhost" }, ["nordhost", 7], ["<b>host</b>"], ["Nordhost"], ["a".repeat(25)], [""]]) expect(claimantsOf(not), JSON.stringify(not)).toBeUndefined();
        // (So too where one of them is an account whose name is stored hashed: the registry says it as the text of its
        // number, which is not taken as a name here. The registrants that ARE names are not shown as if they were all.)
        // (`tkbznonku` is such an account: the text of its number begins with `#`.)
        expect(claimantsOf(["nordhost", accountName(accountNumber("tkbznonku"))])).toBeUndefined();
    });

    it("is the person's own, for their files, only where a host the account itself lists registered it", () => {
        // The domain's claimants, and the account's own list: the question names only what is in both.
        expect(ownHosts(["nordhost"], ["nordhost", "suedhost"])).toEqual(["nordhost"]);
        expect(ownHosts(["squatter", "nordhost"], ["nordhost"])).toEqual(["nordhost"]);
        // A REGISTERED HOST THE ACCOUNT DOES NOT LIST: none of them is the person's own (`hostVerdict` then asks only about contacting it).
        expect(ownHosts(["otherhost"], ["nordhost"])).toEqual([]);
        expect(ownHosts(["otherhost"], [])).toEqual([]);
        expect(ownHosts([], ["nordhost"])).toEqual([]);
        // Only the first sixteen of a list count.
        const many = Array.from({ length: 20 }, (_, i) => `host${i}`);
        expect(MAX_OWN_HOSTS).toBe(16);
        expect(ownHosts(["host15"], many)).toEqual(["host15"]);
        expect(ownHosts(["host16"], many)).toEqual([]);
    });

    // S3 of the landing review: the question stayed up through an account change while its buttons were held,
    // and a press then wrote a line for the new account. A step that keeps a held question on an account change,
    // or answers a press of another account than the one asked, fails here.
    it("goes with the account it was put to, also while its buttons are held, and is answered by no other account", () => {
        const asked = { as: "alice", since: 1_000 };
        const press = (who: string | undefined, now: number) => questionStep(asked, { press: true, who, now, holdMs: 1_200 });
        // The account changes 100 ms after the question came up (its buttons take no press for 1.2 s): it goes.
        expect(questionStep(asked, { account: true })).toBe("go");
        expect(questionStep({ as: "alice", since: Date.now() }, { account: true })).toBe("go");
        // A press: nothing while held, an answer after, by the account that was asked.
        expect(press("alice", 1_100)).toBe("keep");
        expect(press("alice", 2_199)).toBe("keep");
        expect(press("alice", 2_200)).toBe("answer");
        // By another account, or by nobody: the question goes, held or not, and is never answered.
        expect(press("bob", 5_000)).toBe("go");
        expect(press("bob", 1_100)).toBe("go");
        expect(press(undefined, 5_000)).toBe("go");
        // No question up: nothing to do.
        expect(questionStep(undefined, { account: true })).toBe("keep");
        expect(questionStep(undefined, { press: true, who: "alice", now: 5_000, holdMs: 1_200 })).toBe("keep");
    });
});

// ---------------------------------------------------------------------
// ANY https SERVER AN APP WANTS TO CONTACT (the owner, 20 Dec 2026, relayed: "allow https to any host (Home must still
// approve)"): one rule and the same guards; what differs is the sentence, which says only what the registry knows.

/** Every text of `letters`, up to `most` of them long. */
const texts = function* (letters: string[], most: number, begun = ""): Generator<string> {
    if (begun) yield begun;
    if (begun.length < most) for (const letter of letters) yield* texts(letters, most, begun + letter);
};
const LABEL63 = "a".repeat(63);
const NAME253 = `${LABEL63}.${LABEL63}.${LABEL63}.${"a".repeat(61)}`;

describe("a server an app wants to contact: which hosts a person may be asked about", () => {
    it("the form of a host is the supervisor's own (Supervisor outside.ts `hostFault`): the two say the same of every short text of the letters a host is written in, or mistaken with", () => {
        const apart = [...texts(["a", "1", "0", "-", ".", ":", "A", "/"], 6)].filter((text) => isOutsideHost(text) !== (hostFault(text) === undefined));
        expect(apart).toEqual([]);
    });
    it.each([
        ["btc.example.org:8332", true],
        ["a.example:65535", true],
        ["a.example:65536", false],
        ["a.example:8443:1", false],
        [`${NAME253}:65535`, true],
        [`${LABEL63}.${LABEL63}.${LABEL63}.${LABEL63}`, false],
        [`${"a".repeat(64)}.example`, false],
    ])("and of what those texts are too short for: %s", (host, is) => {
        expect([isOutsideHost(host), hostFault(host) === undefined]).toEqual([is, is]);
    });
    it("what is not a text is no host", () => {
        expect([7, null, undefined, ["a.example"]].map((not) => isOutsideHost(not))).toEqual([false, false, false, false]);
    });
    it("a host's name is the host without its port", () => {
        expect(["btc.example.org:8332", "btc.example.org"].map(nameOf)).toEqual(["btc.example.org", "btc.example.org"]);
    });

    it("a server a person may be asked to let an app contact: any such host", () => {
        expect(["btc.example.org", "btc.example.org:8332", "home.psinet.example", "localhost.example", "node.localhost.example:8332", "x-files-mirror.example", "a.x-files.example"].filter((host) => !isContactHost(host))).toEqual([]);
    });
    it("but LOOPBACK IS NOT OPENED: nothing under `localhost`, with a port or without", () => {
        expect(["node.localhost", "node.localhost:8332", "a.b.localhost:8443"].filter(isContactHost)).toEqual([]);
    });
    it("nor THE FORM OF A HOST OF FILES (`x-files.<domain>`): only the question about the person's own host writes that line", () => {
        expect(["x-files.nordhost.example", "x-files.nordhost.example:8443"].filter(isContactHost)).toEqual([]);
    });
    it("nor anything the supervisor's list would not take", () => {
        expect(["localhost", "10.0.0.1:8332", "BTC.example.org", "btc.example.org/rpc"].filter(isContactHost)).toEqual([]);
    });

    it("what an app may ask the dock about at all: a registry domain as before (the registry's answer decides, also for a name under `localhost`, a numbered one, the form of a host of files)", () => {
        expect(["nordhost.example", "hosta.psihosts.localhost", "10.0.0.1", "x-files.nordhost.example"].filter((host) => !mayBeAsked(host))).toEqual([]);
    });
    it("or a server with its port", () => {
        expect(mayBeAsked("btc.example.org:8332")).toBe(true);
    });
    it("but with a port nothing that nobody is asked about: not loopback, not a host of files, not a numbered host, not a port that is none", () => {
        expect(["node.localhost:8332", "x-files.nordhost.example:8443", "10.0.0.1:8332", "btc.example.org:0"].filter(mayBeAsked)).toEqual([]);
    });
    it("and as before: not a single label, not upper case, no path, no user, not what is no text", () => {
        expect(["localhost", "NORDHOST.example", "nordhost.example/x", "nordhost.example@evil.com", "", 7, null].filter(mayBeAsked)).toEqual([]);
    });

    it("\"Don't allow\" is kept for the host as it was written: the name alone, or another port, is its own question", () => {
        const refused = (host: string) => linesOf([{ app: "wallet", via: "wallet", host, at: 5, refused: true }], "wallet");
        expect(["btc.example.org:8332", "btc.example.org", "btc.example.org:8333"].map((host) => refusedLine(refused("btc.example.org:8332"), "wallet", host))).toEqual([true, false, false]);
        expect(refusedLine(refused("btc.example.org"), "wallet", "btc.example.org:8332")).toBe(false);
    });
});

describe("a server an app wants to contact: what the registry's answer makes of the question", () => {
    const here = { host: "home.psinet.example" };
    /** (`mine` left out: the account lists no host. To say that its list could not be read, `hostVerdict` is called as it is.) */
    const verdict = (host: string, registered: string[] | undefined, mine: string[] = []) => hostVerdict(host, here, { registered, mine });
    const contact = (host: string, claimants: string[]) => ({ ask: { kind: "contact", host, claimants } });
    const [unregistered, notYours] = [{ no: "not-registered" }, { no: "not-your-host" }];

    it("THE PERSON'S OWN REGISTERED HOST: the question about their files, as before, naming only the hosts that are theirs", () => {
        expect(verdict("nordhost.example", ["squatter", "nordhost"], ["nordhost", "suedhost"])).toEqual({ ask: { kind: "files", host: "nordhost.example", claimants: ["nordhost"] } });
    });
    it("(as before also on a development network, whose hosts are under `localhost`)", () => {
        expect(verdict("hosta.psihosts.localhost", ["hosta"], ["hosta"])).toEqual({ ask: { kind: "files", host: "hosta.psihosts.localhost", claimants: ["hosta"] } });
    });
    it("REGISTERED AS A HOST BY OTHERS ONLY: asked about contacting it, everybody who registered it named; not about the person's files", () => {
        expect(verdict("kumo.example", ["otherhost", "kumo-2"], ["nordhost"])).toEqual(contact("kumo.example", ["otherhost", "kumo-2"]));
    });
    it("(also where the account lists no host at all, and where the host is under this network's own root)", () => {
        expect([verdict("kumo.example", ["otherhost"], []), verdict("hosta.psinet.example", ["hosta"], ["nordhost"])]).toEqual([contact("kumo.example", ["otherhost"]), contact("hosta.psinet.example", ["hosta"])]);
    });
    it("NOBODY REGISTERED IT: asked about contacting it, with nobody named", () => {
        expect(verdict("btc.example.org", [])).toEqual(contact("btc.example.org", []));
    });
    it("A HOST WITH A PORT is asked about as it was written", () => {
        expect(verdict("btc.example.org:8332", [])).toEqual(contact("btc.example.org:8332", []));
    });
    it("and never as a host of files, though its name be the person's own registered host: the registry keeps no port. Who registered the name is named", () => {
        expect(verdict("nordhost.example:8332", ["squatter", "nordhost"], ["nordhost"])).toEqual(contact("nordhost.example:8332", ["squatter", "nordhost"]));
    });
    it("(so the account's own list of hosts is read only for a registered name without a port)", () => {
        expect([readsOwnHosts("nordhost.example", ["nordhost"]), readsOwnHosts("nordhost.example:8332", ["nordhost"]), readsOwnHosts("nordhost.example", []), readsOwnHosts("nordhost.example", undefined)]).toEqual([true, false, false, false]);
    });
    it("(and a list that was not read does not stand in the way of a host with a port)", () => {
        expect(hostVerdict("nordhost.example:8332", here, { registered: ["nordhost"], mine: undefined })).toEqual(contact("nordhost.example:8332", ["nordhost"]));
    });

    it("NOT ASKED, ANSWERED AS BEFORE: a name under `localhost` that is not the person's own host", () => {
        expect([verdict("node.localhost", []), verdict("node.localhost", ["otherhost"], ["nordhost"])]).toEqual([unregistered, notYours]);
    });
    it("NOT ASKED, ANSWERED AS BEFORE: the form of a host of files", () => {
        expect([verdict("x-files.kumo.example", []), verdict("x-files.kumo.example", ["otherhost"], ["nordhost"])]).toEqual([unregistered, notYours]);
    });
    it("NOT ASKED, ANSWERED AS BEFORE: a numbered host", () => {
        expect([verdict("10.0.0.1", []), verdict("10.0.0.1", ["otherhost"], ["nordhost"])]).toEqual([unregistered, notYours]);
    });
    it("NOT ASKED, ANSWERED AS BEFORE: a name of this network itself that nobody registered (it is not \"a server outside\")", () => {
        expect([verdict("psinet.example", []), verdict("chat.psinet.example", []), verdict("chat.psinet.example:8443", [])]).toEqual([unregistered, unregistered, unregistered]);
    });
    it("(a look-alike of the network's root is outside it, and is asked about)", () => {
        expect(verdict("evil-psinet.example", [])).toEqual(contact("evil-psinet.example", []));
    });

    it("A REGISTRY THAT CANNOT BE READ REFUSES: nobody is told \"nobody vouches\" of a server the dock could not ask about", () => {
        expect([verdict("btc.example.org", undefined), verdict("btc.example.org:8332", undefined)]).toEqual([{ failed: true }, { failed: true }]);
    });
    it("and so does the account's own list of hosts, where it is needed: nobody is told \"registered by others\" of what may be their own", () => {
        expect(hostVerdict("nordhost.example", here, { registered: ["nordhost"], mine: undefined })).toEqual({ failed: true });
    });

    it("THE LINE AN ANSWER WRITES, \"Allow\" or \"Don't allow\": for the person's own host of files `x-files.<domain>`, as before", () => {
        expect(lineHost({ kind: "files", host: "nordhost.example" })).toBe("x-files.nordhost.example");
    });
    it("THE LINE AN ANSWER WRITES: for a server, the host exactly as the person was shown it, its port with it", () => {
        expect([lineHost({ kind: "contact", host: "btc.example.org:8332" }), lineHost({ kind: "contact", host: "kumo.example" })]).toEqual(["btc.example.org:8332", "kumo.example"]);
    });
});

describe("a server an app wants to contact: the dock's look-up, from the app's ask to the question", () => {
    const here = { host: "home.psinet.example" };
    const [NO_PORT, PORTED] = ["kumo.example", "btc.example.org:8332"];
    type State = { who: string | undefined; front: string | undefined; asking: boolean; looking: boolean; answered: number | undefined; lines: { app: string; via: string; host: string; at: number; refused?: true }[] | undefined; registry: Record<string, string[]> | undefined; mine: string[] | undefined };
    /**
     * A dock as the look-up sees it: alice signed in, the wallet in front, no question up, an empty list at the
     * supervisor, and a registry in which the account's own host registered one domain and somebody else's host another.
     * `meanwhile`: what happens while the registry is being read. The registry is the Hosts plugin's: it answers for
     * a domain, and refuses what is none (a port).
     */
    const dock = (over: Partial<State> = {}, meanwhile: (state: State) => void = () => undefined) => {
        const state: State = { who: "alice", front: "wallet", asking: false, looking: false, answered: undefined, lines: [], registry: { "nordhost.example": ["nordhost"], "kumo.example": ["otherhost"] }, mine: ["nordhost"], ...over };
        const read: string[] = [];
        const asked: HostQuestion[] = [];
        const whileRead: boolean[] = [];
        const deps: HostDeps = {
            lines: async (app) => {
                read.push(`lines ${app}`);
                return state.lines;
            },
            claimants: async (name) => {
                read.push(`claimants ${name}`);
                whileRead.push(state.looking);
                meanwhile(state);
                if (!state.registry || !isHostDomain(name)) throw new Error("no answer");
                return state.registry[name] ?? [];
            },
            myHosts: async () => {
                read.push("myHosts");
                if (!state.mine) throw new Error("no answer");
                return state.mine;
            },
            now: () => ({ who: state.who, front: state.front, asking: state.asking, looking: state.looking, answered: state.answered }),
            looking: (on) => void (state.looking = on),
            asks: (question) => void (asked.push(question), (state.asking = true)),
            where: here,
        };
        const ask = (host: string, how: Partial<{ ask: boolean; pressed: boolean; at: number }> = {}): Promise<HostOutcome> => hostLookUp({ app: "wallet", host, ask: true, pressed: true, at: 1_000_000, as: "alice", ...how }, deps);
        return { state, read, asked, whileRead, ask };
    };
    const line = (host: string) => ({ app: "wallet", via: "wallet", host, at: 5 });
    const refused = (host: string) => ({ ...line(host), refused: true as const });
    /** What a look-up came to: its answer, what was read of the registry for it (after the supervisor's list for the app, which every look-up reads, once), and what was put to the person. */
    const came = async (t: ReturnType<typeof dock>, host: string, how?: Parameters<ReturnType<typeof dock>["ask"]>[1]) => {
        const answer = await t.ask(host, how);
        expect(t.read[0]).toBe("lines wallet");
        return [answer, t.read.slice(1), t.asked];
    };

    it("the person's own host: the registry and the account's own list are read, and the question about their files is put", async () => {
        expect(await came(dock(), "nordhost.example")).toEqual([{ answer: "asked" }, ["claimants nordhost.example", "myHosts"], [{ kind: "files", host: "nordhost.example", claimants: ["nordhost"] }]]);
    });
    it("a host others registered: the question about contacting it is put, naming them", async () => {
        expect(await came(dock(), NO_PORT)).toEqual([{ answer: "asked" }, ["claimants kumo.example", "myHosts"], [{ kind: "contact", host: "kumo.example", claimants: ["otherhost"] }]]);
    });
    it("a server with a port that nobody registered: the registry is asked about its NAME (it keeps no port), the account's list is not read, and the question names the host as it was asked", async () => {
        expect(await came(dock(), PORTED)).toEqual([{ answer: "asked" }, ["claimants btc.example.org"], [{ kind: "contact", host: "btc.example.org:8332", claimants: [] }]]);
    });

    // THE GUARDS, UNCHANGED, FOR THE NEW QUESTIONS: nothing of the registry is read and nobody is asked.
    it.each([NO_PORT, PORTED])("not for an app that is not in front: %s", async (host) => {
        expect(await came(dock({ front: "chat" }), host)).toEqual([{ answer: "no", why: "not-asked" }, [], []]);
    });
    it.each([NO_PORT, PORTED])("not while the dock's own page is in front: %s", async (host) => {
        expect(await came(dock({ front: undefined }), host)).toEqual([{ answer: "no", why: "not-asked" }, [], []]);
    });
    it.each([NO_PORT, PORTED])("not without the person's press a moment ago: %s", async (host) => {
        expect(await came(dock(), host, { pressed: false })).toEqual([{ answer: "no", why: "no-press" }, [], []]);
    });
    it.each([NO_PORT, PORTED])("not where the app only asks what is allowed now: %s", async (host) => {
        expect(await came(dock(), host, { ask: false })).toEqual([{ answer: "no", why: "not-asked" }, [], []]);
    });
    it.each([NO_PORT, PORTED])("never again after \"Don't allow\" for that host (its line is on the supervisor's list, refused): %s", async (host) => {
        expect(await came(dock({ lines: [refused(host)] }), host)).toEqual([{ answer: "no", why: "refused-before" }, [], []]);
    });
    it("nor after \"Don't allow\" to the question about the person's own host: that line is `x-files.<domain>`, refused", async () => {
        expect(await came(dock({ lines: [refused("x-files.nordhost.example")] }), "nordhost.example")).toEqual([{ answer: "no", why: "refused-before" }, [], []]);
    });
    it("a refused host is answered so with no press and not in front too: the app hears why it is not asked", async () => {
        expect(await came(dock({ lines: [refused(PORTED)], front: "chat" }), PORTED, { pressed: false, ask: false })).toEqual([{ answer: "no", why: "refused-before" }, [], []]);
    });
    it("THE REFUSAL IS OF THAT HOST AND THAT PLUGIN: the refused name alone is no refusal of its port, nor is another plugin's refused line. Those are asked about", async () => {
        expect((await came(dock({ lines: [refused("btc.example.org")] }), PORTED))[0]).toEqual({ answer: "asked" });
        expect((await came(dock({ lines: [{ ...refused(PORTED), via: "bridge" }] }), PORTED))[0]).toEqual({ answer: "asked" });
    });
    it("TAKEN BACK in Settings (the line is off the list), the host is asked about as one never asked about", async () => {
        const t = dock({ lines: [refused(PORTED)] });
        expect((await t.ask(PORTED)).answer).toBe("no");
        t.state.lines = [];
        expect([await t.ask(PORTED), t.asked]).toEqual([{ answer: "asked" }, [{ kind: "contact", host: PORTED, claimants: [] }]]);
    });
    it("THE LIST IS READ AT EACH ASK, for the app that asked: what was refused is never answered from what the dock kept", async () => {
        const t = dock();
        await t.ask(PORTED, { pressed: false });
        t.state.lines = [refused(PORTED)];
        expect(await t.ask(PORTED)).toEqual({ answer: "no", why: "refused-before" });
        expect(t.read.filter((what) => what.startsWith("lines"))).toEqual(["lines wallet", "lines wallet"]);
    });
    it.each([NO_PORT, PORTED])("not while another question is up: %s", async (host) => {
        expect(await came(dock({ asking: true }), host)).toEqual([{ answer: "no", why: "not-asked" }, [], []]);
    });
    it.each([NO_PORT, PORTED])("not while the registry is being read for another: %s", async (host) => {
        expect(await came(dock({ looking: true }), host)).toEqual([{ answer: "no", why: "not-asked" }, [], []]);
    });

    it("a host that has its line already is allowed with no press, not in front, and nothing is read or asked", async () => {
        expect(await came(dock({ lines: [line(PORTED)], front: "chat" }), PORTED, { pressed: false, ask: false })).toEqual([{ answer: "allowed" }, [], []]);
    });
    it("the line of the name alone is not the line of its port: that is asked about", async () => {
        expect((await came(dock({ lines: [line("btc.example.org")] }), PORTED))[0]).toEqual({ answer: "asked" });
    });
    it("a list the supervisor does not give allows nothing: the guards answer as for a host with no line", async () => {
        expect((await came(dock({ lines: undefined }), PORTED, { pressed: false }))[0]).toEqual({ answer: "no", why: "no-press" });
        expect((await came(dock({ lines: undefined, front: "chat" }), PORTED))[0]).toEqual({ answer: "no", why: "not-asked" });
    });
    it.each([NO_PORT, PORTED])("AND NOBODY IS ASKED BY IT: whether the person said \"Don't allow\" is not known, so where the question would have come the look-up fails, with nothing read of the registry: %s", async (host) => {
        const t = dock({ lines: undefined });
        expect([...(await came(t, host)), t.state.looking]).toEqual([{ answer: "failed" }, [], [], false]);
    });

    it("the account changed while the list was read: the app that asked is told nothing, and nothing is read", async () => {
        const t = dock();
        t.state.who = "bob";
        expect(await came(t, PORTED)).toEqual([{ answer: "silent" }, [], []]);
    });
    it.each([
        ["the account changed", (state: State) => void (state.who = "bob")],
        ["another app came to the front", (state: State) => void (state.front = "chat")],
        ["another question came up", (state: State) => void (state.asking = true)],
    ])("while the registry was read %s: nobody is asked", async (_what, meanwhile) => {
        const t = dock({}, meanwhile);
        expect([await t.ask(PORTED), t.asked]).toEqual([{ answer: "no", why: "not-asked" }, []]);
    });

    it("while the registry is read the dock is busy, and it is not once the question is up", async () => {
        const t = dock();
        await t.ask(PORTED);
        expect([t.whileRead, t.state.looking]).toEqual([[true], false]);
    });
    it("A REGISTRY THAT CANNOT BE READ: the look-up fails, nobody is asked, and the dock is not left busy", async () => {
        const t = dock({ registry: undefined });
        expect([await t.ask(PORTED), t.asked, t.state.looking]).toEqual([{ answer: "failed" }, [], false]);
    });
    it("the account's own list cannot be read, for a registered name: the same", async () => {
        const t = dock({ mine: undefined });
        expect([await t.ask(NO_PORT), t.asked, t.state.looking]).toEqual([{ answer: "failed" }, [], false]);
    });
    it("what nobody is asked about is answered as before, by the registry's word", async () => {
        expect(await came(dock(), "chat.psinet.example")).toEqual([{ answer: "no", why: "not-registered" }, ["claimants chat.psinet.example"], []]);
    });

    // THE HOLD AFTER AN ANSWER: a press on the dock's own answer is no press for the next question (the same rule
    // for a list: hosts-list-core.test.ts).
    it.each([NO_PORT, PORTED])("IN THE HOLD AFTER AN ANSWER an ask is answered as one with no press is, and nothing is read: %s", async (host) => {
        expect(await came(dock({ answered: 1_000_000 - 1 }), host)).toEqual([{ answer: "no", why: "no-press" }, [], []]);
        expect(await came(dock({ answered: 1_000_000 - (ANSWER_HOLD_MS - 1) }), host)).toEqual([{ answer: "no", why: "no-press" }, [], []]);
    });
    it("in the hold a host that has its line is still allowed", async () => {
        expect(await came(dock({ lines: [line(PORTED)], answered: 1_000_000 - 1 }), PORTED)).toEqual([{ answer: "allowed" }, [], []]);
    });
    it("once the hold is over a press counts again, and the question is put", async () => {
        expect((await came(dock({ answered: 1_000_000 - ANSWER_HOLD_MS }), PORTED))[0]).toEqual({ answer: "asked" });
    });
    it("the hold is counted from the answer to the moment the app asked: where nobody answered there is none", () => {
        expect([inAnswerHold(undefined, 0), inAnswerHold(7_000, 7_000), inAnswerHold(7_000, 7_000 + ANSWER_HOLD_MS - 1), inAnswerHold(7_000, 7_000 + ANSWER_HOLD_MS)]).toEqual([false, true, true, false]);
    });
    it("a press counts where the browser said so and it is not the hold: never where the browser did not", () => {
        expect([pressCounts(true, undefined, 9_000), pressCounts(true, 8_999, 9_000), pressCounts(false, undefined, 9_000), pressCounts(false, 8_999, 9_000)]).toEqual([true, false, false, false]);
    });
});

describe("a list of servers: what has the form of a host", () => {
    const long = (letters: number) => `${"a".repeat(63)}.${"b".repeat(63)}.${"c".repeat(63)}.${"d".repeat(63)}.${"e".repeat(letters - 256)}`;
    it("a name of two labels or more in lower case, with or without digits after a colon: whether anybody may be asked about it is another matter", () => {
        const formed = ["a.example", "a.example:8443", "a.example:0", "a.example:65536", "10.0.0.1:80", "node.localhost:8545", "x-files.d.example:8443", long(259)];
        expect(formed.filter((host) => !hasHostForm(host))).toEqual([]);
    });
    it.each([["localhost"], ["a"], ["A.example"], ["a.example:"], ["a.example:123456"], ["a..example"], ["-a.example"], ["a.example/"], ["a.example:80:80"], [" a.example"], [long(260)]])("not: %s", (not) => {
        expect(hasHostForm(not)).toBe(false);
    });
    it("what is no text has not the form, though it would read as a host", () => {
        expect([7, null, undefined, ["a.example"], { toString: () => "a.example" }].map((not) => hasHostForm(not))).toEqual([false, false, false, false, false]);
    });
});
