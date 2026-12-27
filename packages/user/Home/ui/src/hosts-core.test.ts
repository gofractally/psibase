import { describe, expect, it } from "vitest";

import { isApp } from "./desk";
import { MAX_HOSTS, type OutsideLine, allowStep, claimantsOf, cleanApproved, pressedNow, questionStep, domainOf, hasLine, hostOf, isHostDomain, linesKept, linesOf, mayContact, underRoot, withApproval, withoutApproval, MAX_OWN_HOSTS, ownHosts } from "./hosts-core";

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

    it("is refused per app and per domain, by exact name, and the refusal taken back the same way", () => {
        let approved = withApproval(undefined, "ipfs", "nordhost.example");
        expect(mayContact(approved, "ipfs", "nordhost.example")).toBe(true);
        // Another app has no share in it; nor has a parent, a child or a look-alike of the domain.
        expect(mayContact(approved, "chat", "nordhost.example")).toBe(false);
        for (const other of ["example", "a.nordhost.example", "nordhost.example.evil.com", "xnordhost.example"]) expect(mayContact(approved, "ipfs", other), other).toBe(false);
        approved = withApproval(approved, "ipfs", "nordhost.example");
        expect(approved.ipfs).toEqual(["nordhost.example"]);
        approved = withApproval(approved, "chat", "kumo.example");
        approved = withoutApproval(approved, "ipfs", "nordhost.example");
        expect(approved).toEqual({ chat: ["kumo.example"] });
        expect(mayContact(approved, "ipfs", "nordhost.example")).toBe(false);
        for (let i = 0; i < MAX_HOSTS + 4; i++) approved = withApproval(approved, "ipfs", `h${i}.example`);
        expect(approved.ipfs.length).toBe(MAX_HOSTS);
    });

    it("only a refusal that was kept for THAT app is read: an app under a name every object carries by itself has none, as any app with none", () => {
        // (The refusals as the settings hand them: through the one filter.)
        const refused = cleanApproved({ ipfs: ["nordhost.example"] }, isApp)!;
        const apps = ["constructor", "toString", "ipfs", "chat"];
        expect(apps.map((app) => mayContact(refused, app, "nordhost.example"))).toEqual([false, false, true, false]);
        expect(apps.map((app) => Object.entries(withApproval(refused, app, "kumo.example")))).toEqual([
            [["ipfs", ["nordhost.example"]], ["constructor", ["kumo.example"]]],
            [["ipfs", ["nordhost.example"]], ["toString", ["kumo.example"]]],
            [["ipfs", ["nordhost.example", "kumo.example"]]],
            [["ipfs", ["nordhost.example"]], ["chat", ["kumo.example"]]],
        ]);
        expect(apps.map((app) => withoutApproval(refused, app, "nordhost.example"))).toEqual([refused, refused, {}, refused]);
    });

    it("is put to the person only after their press, for the app in front, and never again after a refusal", () => {
        const base = { allowed: false, refused: undefined, app: "ipfs", domain: "nordh0st.example", ask: true, inFront: true, busy: false, pressed: true };
        // Everything in order: the registry is read next (and only a registered domain is asked about).
        expect(allowStep(base)).toBe("look-up");
        // A PAGE'S SCRIPT WITH NO PRESS OF THE PERSON brings up nothing, however often it asks.
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, pressed: false })).toBe("no-press");
        // Not the app in front, no question wanted, or another question up: nothing.
        expect(allowStep({ ...base, inFront: false })).toBe("not-asked");
        expect(allowStep({ ...base, ask: false })).toBe("not-asked");
        expect(allowStep({ ...base, busy: true })).toBe("not-asked");
        // "DON'T ALLOW" IS REMEMBERED, per app and per domain by exact name: the same app is not heard on it again,
        // with a press or without; another app, or another domain, is its own question.
        const refused = withApproval(undefined, "ipfs", "nordh0st.example");
        for (let i = 0; i < 50; i++) expect(allowStep({ ...base, refused })).toBe("refused-before");
        expect(allowStep({ ...base, refused, app: "chat" })).toBe("look-up");
        expect(allowStep({ ...base, refused, domain: "nordhost.example" })).toBe("look-up");
        // Taken back in Settings: asked like the first time.
        expect(allowStep({ ...base, refused: withoutApproval(refused, "ipfs", "nordh0st.example") })).toBe("look-up");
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

    it("fails closed where the browser does not say the person pressed: no question, no host added", () => {
        expect(pressedNow({ userActivation: { isActive: true } })).toBe(true);
        // No `userActivation` at all (an older browser), none of it, or anything but the browser's own `true`.
        for (const nav of [undefined, null, {}, { userActivation: undefined }, { userActivation: null }, { userActivation: {} }, { userActivation: { isActive: false } }, { userActivation: { isActive: "true" } }, { userActivation: { isActive: 1 } }, { userActivation: { hasBeenActive: true } }])
            expect(pressedNow(nav as never), JSON.stringify(nav)).toBe(false);
        // And with no press nothing is asked, so nothing can be allowed: the registry is not even read. (No browser
        // is known by its name anywhere: what decides is what `navigator.userActivation` says, and only `true`.)
        const asked = (nav: unknown) => allowStep({ allowed: false, refused: undefined, app: "ipfs", domain: "nordhost.example", ask: true, inFront: true, busy: false, pressed: pressedNow(nav as never) });
        expect(asked({ userActivation: undefined })).toBe("no-press");
        expect(asked({})).toBe("no-press");
        expect(asked({ userActivation: { isActive: 1 } })).toBe("no-press");
        expect(asked({ userActivation: { isActive: true } })).toBe("look-up");
    });

    it("names who registered the domain from the registry's answer, and nobody when the answer is not one", () => {
        expect(claimantsOf(["nordhost"])).toEqual(["nordhost"]);
        expect(claimantsOf(["nordhost", "kumo-2", "nordhost"])).toEqual(["nordhost", "kumo-2"]);
        // NOBODY REGISTERED IT: no question is drawn (main.ts `askHost` refuses with "not-registered").
        expect(claimantsOf([])).toEqual([]);
        // Not a list of account names (an error, markup, a number): nobody, never a name put on the bar.
        for (const not of [undefined, null, "nordhost", { 0: "nordhost" }, ["nordhost", 7], ["<b>host</b>"], ["Nordhost"], ["a".repeat(25)], [""]]) expect(claimantsOf(not), JSON.stringify(not)).toEqual([]);
    });

    it("keeps of stored approvals only apps that are apps and domains that are domains", () => {
        expect(cleanApproved({ ipfs: ["nordhost.example", "NOT.example", 7, "nordhost.example"], "Not An App": ["a.example"], chat: "x", mail: [] }, isApp)).toEqual({ ipfs: ["nordhost.example"] });
        expect(cleanApproved(["a.example"], isApp)).toBeUndefined();
        expect(cleanApproved(null, isApp)).toBeUndefined();
    });

    it("is put to the person only where a host the account itself lists registered it", () => {
        // The domain's claimants, and the account's own list: the question names only what is in both.
        expect(ownHosts(["nordhost"], ["nordhost", "suedhost"])).toEqual(["nordhost"]);
        expect(ownHosts(["squatter", "nordhost"], ["nordhost"])).toEqual(["nordhost"]);
        // A REGISTERED HOST THE ACCOUNT DOES NOT LIST: nobody to ask about, so no question (main.ts answers "not-your-host").
        expect(ownHosts(["otherhost"], ["nordhost"])).toEqual([]);
        expect(ownHosts(["otherhost"], [])).toEqual([]);
        expect(ownHosts([], ["nordhost"])).toEqual([]);
        // Only the first sixteen of a list count.
        const many = Array.from({ length: 20 }, (_, i) => `host${i}`);
        expect(MAX_OWN_HOSTS).toBe(16);
        expect(ownHosts(["host15"], many)).toEqual(["host15"]);
        expect(ownHosts(["host16"], many)).toEqual([]);
        // A list that could not be read is taken as no list (`claimantsOf` of a failed answer).
        expect(ownHosts(["nordhost"], claimantsOf(undefined))).toEqual([]);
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

// THE SUPERVISOR'S LIST AS SETTINGS SHOWS IT (`linesKept`): what was last read of it, for drawing. The supervisor's side
// is the test's hand: each asking, and the way to answer it.
describe("the supervisor's lines as Settings shows them: read when the section is drawn, and again when what was read holds no longer", () => {
    const line = (app: string, host = "x-files.files.example"): OutsideLine => ({ app, via: app, host, at: 1 });
    const made = () => {
        const state = { who: "alice" as string | null, apps: ["ex", "mail"], frame: true, inView: false };
        /** Each asking of the supervisor: for which apps, and the way to answer it. */
        const asked: { apps: readonly string[]; answer(lines: OutsideLine[]): void }[] = [];
        let drawn = 0;
        const kept = linesKept({
            who: () => state.who,
            apps: () => state.apps,
            list: (apps) => (state.frame ? new Promise<OutsideLine[]>((answer) => void asked.push({ apps: [...apps], answer })) : undefined),
            // (Whoever draws: where the section is the one in view it is drawn, and drawing it reads what is due.)
            changed: () => {
                drawn++;
                if (state.inView) kept.due();
            },
        });
        return { kept, state, asked, drawn: () => drawn };
    };
    /** As far as lines read and shown: one of `ex`. */
    const read = async () => {
        const m = made();
        m.kept.due();
        m.asked[0].answer([line("ex")]);
        await Promise.resolve();
        return m;
    };

    it("drawing the section asks the supervisor for the dock's apps, ONCE: drawn again with nothing changed, nothing more is asked; until it answers, no line is shown", () => {
        const m = made();
        m.kept.due();
        m.kept.due();
        expect([m.asked.map((one) => one.apps), m.kept.shown()]).toEqual([[["ex", "mail"]], []]);
    });
    it("its answer is what is shown, and whoever draws is told", async () => {
        const m = await read();
        expect([m.kept.shown(), m.drawn()]).toEqual([[line("ex")], 1]);
    });
    it("ANOTHER ACCOUNT: nothing of the one before's is shown; drawn, it is read again; and an answer that comes for the one before is not kept", async () => {
        const m = made();
        m.kept.due();
        m.state.who = "bob";
        const shown = m.kept.shown();
        m.kept.due();
        m.asked[0].answer([line("ex")]);
        await Promise.resolve();
        expect([shown, m.asked.length, m.kept.shown()]).toEqual([[], 2, []]);
    });
    it("what one account read is not shown to the next", async () => {
        const m = await read();
        m.state.who = "bob";
        m.kept.due();
        expect(m.kept.shown()).toEqual([]);
    });
    it("the dock has another number of apps: read again, for those", async () => {
        const m = await read();
        m.state.apps = ["ex", "mail", "chat"];
        m.kept.due();
        expect(m.asked.map((one) => one.apps)).toEqual([["ex", "mail"], ["ex", "mail", "chat"]]);
    });
    it("nobody is signed in, or there is nobody to ask yet: nothing is asked, and it stays due", () => {
        const m = made();
        m.state.who = null;
        m.kept.due();
        m.state.who = "alice";
        m.state.frame = false;
        m.kept.due();
        const before = m.asked.length;
        m.state.frame = true;
        m.kept.due();
        expect([before, m.asked.length]).toEqual([0, 1]);
    });
    it("`read` asks again whatever is held (a line was taken back), and what was shown stays until the answer", async () => {
        const m = await read();
        m.kept.read();
        expect([m.asked.length, m.kept.shown()]).toEqual([2, [line("ex")]]);
    });

    describe("THE SUPERVISOR'S RECORDS WERE ERASED (`unread`)", () => {
        it("THE LINES ARE SHOWN NO LONGER, at once, and whoever draws is told", async () => {
            const m = await read();
            const before = m.drawn();
            m.kept.unread();
            expect([m.kept.shown(), m.drawn() - before]).toEqual([[], 1]);
        });
        it("the section is not in view: nothing is asked then; THEY ARE READ AGAIN when it is next drawn", async () => {
            const m = await read();
            m.kept.unread();
            const before = m.asked.length;
            m.kept.due();
            expect([before, m.asked.length]).toEqual([1, 2]);
        });
        it("THE SECTION IS THE ONE IN VIEW: they are read again AT ONCE", async () => {
            const m = await read();
            m.state.inView = true;
            m.kept.unread();
            expect(m.asked.length).toBe(2);
        });
        it("an answer to an asking from BEFORE the erasing is not kept (what it lists is erased); the asking after it is", async () => {
            const m = made();
            m.kept.due();
            m.kept.unread();
            m.asked[0].answer([line("ex")]);
            await Promise.resolve();
            const stale = m.kept.shown();
            m.kept.due();
            m.asked[1].answer([]);
            await Promise.resolve();
            m.kept.read();
            m.asked[2].answer([line("mail")]);
            await Promise.resolve();
            expect([stale, m.kept.shown()]).toEqual([[], [line("mail")]]);
        });
    });
});
