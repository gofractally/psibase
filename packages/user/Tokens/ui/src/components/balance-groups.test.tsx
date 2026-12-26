import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

// (The node's library, which a page is given by its host: the list's
// calls to the wallet's plugin go through it, and nothing here calls.)
vi.mock("@psibase/common-lib", () => ({ account: {}, clientPlugin: () => ({}) }));

import { iconOf } from "../lib/host";
import type { Wallet } from "../lib/schemas";
import { iconShownFor } from "../lib/wallet";
import { piecesOf, rowsOf, withTyped, zForm, zGroups, zPluginToken } from "../lib/groups";
import { type TokenList, tokensOf, zTokenList } from "../lib/token-list";
import { BalanceGroups, GroupNotes, GroupTitle } from "./balance-groups";
import { ICON_BOX, TokenIcon } from "./token-icon";
import { Summary, YourTokens } from "./token-list";

// THE CASES, AS A PAGE IS GIVEN THEM. The file is the plugin's records in
// psio's plain JSON (every integer a bare number, bytes an array of
// numbers). A page is not given that: the supervisor writes a plugin's
// answer in I-JSON (rust/psibase_broker/src/reflect.rs), where a 64-bit
// number past 2^53 - 1 is its decimal digits in a string and bytes are
// one string of hex digits. So the file is read here as that, from its
// TEXT: a number JavaScript cannot hold is taken as the digits written
// (never through a float), and a token's `icon` as hex.
const asAPageGetsIt = (text: string): unknown =>
    (JSON.parse as (text: string, reviver: (key: string, value: unknown, context: { source?: string }) => unknown) => unknown)(
        text,
        (key, value, context) => {
            if (typeof value === "number" && !Number.isSafeInteger(value)) return context.source;
            if (key === "icon" && Array.isArray(value))
                return (value as number[]).map((b) => b.toString(16).padStart(2, "0").toUpperCase()).join("");
            return value;
        },
    );
const cases = asAPageGetsIt(
    readFileSync(new URL("../../../client-plugin/tests/view-cases.json", import.meta.url), "utf8"),
) as { groups: unknown; figures: unknown; listed: unknown; forms: unknown };

// THE CASES EVERY VIEW IS HELD TO (../client-plugin/tests/view-cases.json,
// made by the client plugin's own test from its own functions): the page
// draws every case of `groups` and of `figures` and must show every text
// of its `says`, as the terminal view's tests do (cli-view/tests/
// screen.rs). So the two views show the same words for the same state,
// and neither computes them.

/**
 * What a person reads of some markup: its text, spaces as one space.
 * (The pieces of one sentence, a marked name among them, are inline and
 * touch; every other element is a break.)
 */
const words = (markup: string) =>
    markup
        .replace(/<b class="font-medium" data-name="true">|<\/b>/g, "")
        .replace(/<[^>]*>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/&quot;/g, '"')
        .replace(/&amp;/g, "&")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/\s+/g, " ")
        .trim();

/** A wallet that holds nothing, for a list whose icons are not the point. */
const NO_WALLET = { tokens: [], balances: [] } as unknown as Wallet;

const HANDLERS = { busy: false, onToggle: () => {}, onAct: () => {} };

const drawn = (record: unknown, open: ReadonlySet<string> | "all" = new Set()) => {
    const groups = zGroups.parse(record);
    return renderToStaticMarkup(
        <>
            <h1>
                <GroupTitle groups={groups} />
            </h1>
            <GroupNotes groups={groups} />
            <BalanceGroups groups={groups} open={open} {...HANDLERS} />
        </>,
    );
};

type GroupsCase = {
    name: string;
    groups: unknown;
    says: string[];
    says_when_open: Record<string, string[]>;
};
const GROUPS = cases.groups as unknown as GroupsCase[];
const FIGURES = cases.figures as unknown as { name: string; row: unknown; says: string[] }[];
const LISTED = cases.listed as unknown as { name: string; list: unknown; says: string[]; says_not: string[] }[];

describe("one token's balances in three groups, as the plugin answers them", () => {
    it("has the cases of every kind of row", () => {
        expect(GROUPS.length).toBeGreaterThanOrEqual(16);
        expect(FIGURES.length).toBeGreaterThanOrEqual(14);
        expect(LISTED.length).toBeGreaterThanOrEqual(15);
    });

    it.each(GROUPS.map((c) => [c.name, c] as const))("shows every word of: %s", (_, c) => {
        const text = words(drawn(c.groups));
        for (const said of c.says) expect(text).toContain(words(said));
    });

    it.each(GROUPS.map((c) => [c.name, c] as const))(
        "shows the rest of each row once it is opened: %s",
        (_, c) => {
            const text = words(drawn(c.groups, "all"));
            for (const texts of Object.values(c.says_when_open))
                for (const said of texts) expect(text).toContain(words(said));
            // Closed, a row's marks and what is a step away are not drawn
            // (but for the user's own balance, whose marks always are).
            const closed = drawn(c.groups);
            const groups = zGroups.parse(c.groups);
            const own = groups.yours.rows.length === 0 ? 1 : 0;
            expect(closed.split('data-testid="marks"').length - 1).toBe(
                own && groups.balance.marks.length > 0 ? 1 : 0,
            );
        },
    );

    it("is the layout that was approved: three groups, each a table of its rows", () => {
        const first = GROUPS[0];
        const markup = drawn(first.groups);
        const groups = zGroups.parse(first.groups);
        // The three groups, in their order, each with its heading.
        const headings = [...markup.matchAll(/data-testid="group-heading">([^<]*)</g)].map((m) => m[1]);
        expect(headings).toEqual(["YOURS", "HELD FOR YOU", "HELD BY YOU FOR OTHERS"]);
        expect([...markup.matchAll(/data-group="([^"]*)"/g)].map((m) => m[1])).toEqual([
            "yours",
            "held-for-you",
            "held-by-you",
        ]);
        // YOURS always shows its figure, which is the balance to spend.
        expect(markup).toMatch(/data-testid="token-balance">0\.0000</);
        // A row: the other account, the name, the amount, then its action.
        const rows = [...markup.matchAll(/data-testid="address-row"[^>]*data-trustee="([^"]*)"[^>]*data-beneficiary="([^"]*)"/g)].map((m) => [m[1], m[2]]);
        expect(rows).toEqual([
            ["genesis", "alice"],
            ["vserver", "alice"],
            ["alice", "bob"],
        ]);
        const text = words(markup);
        // (The button's words are the plugin's, with the token's label in them.)
        const claim = groups.held_for_you.rows[0].actions[0].label;
        expect(claim).toMatch(/^Accept .+'s terms to claim$/);
        expect(text).toContain(`genesis Welcome · waiting 100.0000 ${claim} Send back`);
        expect(text).toContain("vserver Fuel 122.4500 only @vserver moves it");
        expect(text).toContain("bob Payment · waiting 25.0000 Take back");
        // The headings of the columns are the plugin's.
        expect(text).toContain("Kept by Name Amount");
        expect(text).toContain("Belongs to Name Amount");
        // Every action of every row is a button that carries its draft's kind.
        const buttons = markup.split('data-testid="row-action"').length - 1;
        expect(buttons).toBe(rowsOf(groups).reduce((n, row) => n + row.actions.length, 0));
    });

    it("draws an empty group as one quiet line, never as an empty table", () => {
        const alone = GROUPS.find((c) => c.name === "a balance and nothing else")!;
        const markup = drawn(alone.groups);
        expect(markup).not.toContain('data-testid="group-rows"');
        expect(markup).not.toContain('data-testid="group-columns"');
        expect([...markup.matchAll(/data-testid="none-held-for-(?:me|others)">([^<]*)</g)].map((m) => m[1])).toEqual([
            "Nothing is held for you",
            "You hold nothing for others",
        ]);
        expect(markup).toMatch(/data-testid="token-balance">1,204\.5000</);
    });

    it("puts the user's own sub-accounts under YOURS, with the total on its line", () => {
        const subs = GROUPS.find((c) => c.name.startsWith("sub-accounts of one's own"))!;
        const markup = drawn(subs.groups);
        expect(markup).toMatch(/data-group="yours"[\s\S]*data-testid="group-total">1,456\.0000</);
        // To spend is the balance's own row there.
        expect(markup).toMatch(/data-testid="token-balance">1,204\.5000</);
        expect(words(markup)).toContain("savings 250.0000 Put in Take out");
    });

    it("marks the accounts a sentence names, and never what somebody wrote", () => {
        expect(piecesOf("only @vserver moves it", ["vserver"])).toEqual([
            { text: "only ", name: false },
            { text: "@vserver", name: true },
            { text: " moves it", name: false },
        ]);
        // A name the record does not list is text; a longer name is not cut.
        expect(piecesOf("thanks @carol", [])).toEqual([{ text: "thanks @carol", name: false }]);
        expect(piecesOf("@bobby and @bob", ["bob", "bobby"]).filter((p) => p.name).map((p) => p.text)).toEqual(["@bobby", "@bob"]);
        // A waiting payment's name begins with its memo: drawn as written.
        const waiting = GROUPS.find((c) => c.name === "a payment that waits for an account that accepted the token")!;
        expect(drawn(waiting.groups, "all")).not.toMatch(/data-name[^>]*>@carol/);
    });
});

describe("a tag of the cases is kept exactly", () => {
    // FAULT: a tag read as a float (two tags past 2^53 are then one, and
    // the row's command is sent for an address that does not exist).
    it("past 2^53 it is the digits that were written, in the row and in what goes back", () => {
        const rows = GROUPS.flatMap((c) => rowsOf(zGroups.parse(c.groups)));
        const big = rows.filter((row) => BigInt(row.address.tag) > BigInt(Number.MAX_SAFE_INTEGER));
        expect(big.length).toBeGreaterThan(0);
        const text = readFileSync(
            new URL("../../../client-plugin/tests/view-cases.json", import.meta.url),
            "utf8",
        );
        for (const row of big) {
            // The very digits of the file, which a float would have changed.
            expect(text).toContain(`"tag": ${row.address.tag},`);
            expect(String(Number(row.address.tag))).not.toBe(row.address.tag);
        }
        const drawnRows = GROUPS.map((c) => drawn(c.groups)).join("");
        for (const row of big) expect(drawnRows).toContain(`data-tag="${row.address.tag}"`);
        // No tag is "0" on the page, never an empty text.
        expect(rows.every((row) => /^(0|[1-9][0-9]*)$/.test(row.address.tag))).toBe(true);
    });
});

describe("a token's icon", () => {
    const g = globalThis as { window?: unknown };
    afterEach(() => {
        delete g.window;
    });
    // The 36 bytes of a content id (a raw block's: 01 55 12 20, then its
    // sha-256), as the plugin writes them for a page: hex digits.
    const HANDLE = `01551220${"ab".repeat(32)}`.toUpperCase();
    const token = (icon: string) =>
        zPluginToken.parse({
            ...(FIGURES[0].row as { token: object }).token,
            icon,
        });

    it("is no icon where the plugin wrote none, and the lettered disc is drawn", () => {
        expect(token("").icon).toBe("");
        const markup = renderToStaticMarkup(<TokenIcon tokenId={7} icon="" accepted />);
        expect(markup).not.toContain("<img");
        expect(markup).toContain("aria-hidden");
        // Every token of the cases has none.
        for (const c of FIGURES) expect(zPluginToken.parse((c.row as { token: unknown }).token).icon).toBe("");
    });

    // FAULT: the icon asked of the wallet's own site (`/icon/<id>`, which
    // is gone), or of the Files app by anything but the content id; or
    // (met in the browser: net::ERR_BLOCKED_BY_ORB, the lettered disc
    // drawn for a token that has an icon) asked of the Files app's own
    // host, which the node refuses a page of another app.
    it("is loaded from the Files app of the page's own network, by its content id, through the page's own host", () => {
        const icon = token(HANDLE).icon;
        // `b`, then the 36 bytes in base32, lower case, no padding: 59 characters.
        expect(icon).toMatch(/^b[a-z2-7]{58}$/);
        expect(icon).toBe(iconOf(HANDLE.toLowerCase()));
        g.window = { location: { href: "https://tokens.open.localhost:8080/token/7" } };
        const markup = renderToStaticMarkup(<TokenIcon tokenId={7} icon={icon} accepted />);
        expect(markup).toContain(`<img src="https://tokens.open.localhost:8080/proxy/ipfs/ipfs/${icon}"`);
        expect(markup).not.toContain("/icon/");
        expect(markup).not.toContain("//ipfs.");
        // Another image is another address.
        expect(iconOf(`01551220${"cd".repeat(32)}`)).not.toBe(icon);
    });

    // FAULT: the image drawn at its file's own pixel size (a small file
    // can say it is very large), or decoded in the way of the page's
    // first paint.
    it("is drawn in a box of fixed width and height, and decoded off the page's own work", () => {
        g.window = { location: { href: "https://tokens.open.localhost:8080/token/7" } };
        const markup = renderToStaticMarkup(<TokenIcon tokenId={7} icon={token(HANDLE).icon} accepted />);
        const img = markup.match(/<img[^>]*>/)?.[0] ?? "";
        expect(img).toContain(`width="${ICON_BOX}"`);
        expect(img).toContain(`height="${ICON_BOX}"`);
        expect(img).toContain('decoding="async"');
        expect(ICON_BOX).toBe(36);
    });

    // FAULT: an image fetched for a token the user has not accepted.
    // Anybody can send anybody a token; its icon is a file its issuer
    // chose. Until the user accepts it nothing of it is asked for.
    it("is not asked for of a token that only waits to be accepted: the lettered disc is drawn", () => {
        g.window = { location: { href: "https://tokens.open.localhost:8080/token/7" } };
        const icon = token(HANDLE).icon;
        const markup = renderToStaticMarkup(<TokenIcon tokenId={7} icon={icon} accepted={false} />);
        expect(markup).not.toContain("<img");
        expect(markup).not.toContain(icon);
        expect(markup).toContain("aria-hidden");

        // Which tokens that is: one the user has a balance of (which may
        // be empty), or one the user issues. Not one that waits, not one
        // only held for the user, not one the wallet does not know, and
        // nobody's when nobody is signed in.
        const info = (id: number, issuer: string) => ({ id, issuer });
        const wallet = {
            tokens: [info(7, "mallory"), info(8, "bob"), info(9, "alice"), info(10, "mallory")],
            balances: [
                { tokenId: 7, accepted: false },
                { tokenId: 8, accepted: true },
            ],
        } as unknown as Wallet;
        expect(iconShownFor(wallet, "alice", 7)).toBe(false);
        expect(iconShownFor(wallet, "alice", 8)).toBe(true);
        expect(iconShownFor(wallet, "alice", 9)).toBe(true);
        expect(iconShownFor(wallet, "alice", 10)).toBe(false);
        expect(iconShownFor(wallet, "alice", 11)).toBe(false);
        expect(iconShownFor(wallet, "", 9)).toBe(false);
    });

    // FAULT: the list of the user's tokens fetching the icon of a row
    // that is there only because something waits.
    it("is the lettered disc on the list's row of a token that waits, and the image on an accepted one's", () => {
        g.window = { location: { href: "https://tokens.open.localhost:8080/" } };
        const answered = zTokenList.parse(LISTED[0].list);
        const first = tokensOf(answered)[0];
        const row = { ...first, token: { ...first.token, icon: token(HANDLE).icon, issuer: "mallory" } };
        const list = (accepted: boolean) =>
            renderToStaticMarkup(
                <MemoryRouter>
                    <YourTokens
                        wallet={{ tokens: [row.token], balances: [{ tokenId: row.token.id, accepted }] } as unknown as Wallet}
                        user="alice"
                        list={{ ...answered, groups: [{ ...answered.groups[0], tokens: [row] }] }}
                    />
                </MemoryRouter>,
            );
        expect(list(false)).not.toContain("<img");
        expect(list(true)).toContain(`<img src="https://tokens.open.localhost:8080/proxy/ipfs/ipfs/${row.token.icon}"`);
    });

    it("is none where what was written is not a handle's 36 bytes", () => {
        for (const bad of ["ab", HANDLE.slice(2), `${HANDLE}00`, "z".repeat(72), "/icon/7"])
            expect(iconOf(bad), bad).toBe("");
    });
});

describe("the person's list of tokens, as the plugin answers it", () => {
    /** A case's list, as the page holds it. */
    const read = (at: number) => zTokenList.parse(LISTED[at].list);
    const drawnList = (list: TokenList, side = false) =>
        renderToStaticMarkup(
            <MemoryRouter>
                <YourTokens wallet={NO_WALLET} user="alice" list={list} side={side} />
            </MemoryRouter>,
        );

    // FAULT: more than one number under a token (a line for each amount,
    // "Held by you 0.0000" among them), or a number the page works out
    // or cuts by a rule of its own.
    it.each(LISTED.map((c) => [c.name, c] as const))("shows one number of a token, the plugin's: %s", (_, c) => {
        const list = zTokenList.parse(c.list);
        const row = tokensOf(list)[0];
        for (const markup of [drawnList(list), drawnList(list, true)]) {
            const text = words(markup);
            for (const said of c.says) expect(text).toContain(words(said));
            for (const label of c.says_not) expect(text).not.toContain(label);
            // One number a row, as the plugin wrote it.
            const numbers = [...markup.matchAll(/<div[^>]*data-testid="token-total"[^>]*>([^<]*)<\/div>/g)];
            expect(numbers.map((m) => m[1])).toEqual([row.total]);
            // With it, for whoever asks (a pointer held over it, a walk):
            // the plugin's amounts in full, those that are not zero, no other.
            const [tag] = numbers[0];
            for (const id of ["yours", "held-for-you", "held-by-you"]) {
                const full = row.figures.find((figure) => figure.id === id)?.figure;
                if (full === undefined) expect(tag).not.toContain(`data-${id}=`);
                else expect(tag).toContain(`data-${id}="${full}"`);
            }
            expect(row.figures.every((figure) => !figure.zero)).toBe(true);
            expect(markup).toContain(`href="/token/${row.token.id}"`);
        }
    });

    // FAULT: a number at the top that reads as a balance ("3 tokens").
    it("has no count of the tokens", () => {
        const markup = renderToStaticMarkup(
            <>
                <Summary wallet={{ pending: [], morePending: false } as unknown as Wallet} user="alice" />
                <MemoryRouter>
                    <YourTokens wallet={NO_WALLET} user="alice" list={read(1)} />
                </MemoryRouter>
            </>,
        );
        expect(words(markup)).toContain("Nothing is waiting for you");
        expect(words(markup)).not.toMatch(/\d+ tokens?\b/);
    });

    // FAULT: a person's own name standing FOR the token: a name anybody
    // can type ("psi") shown with no unique name beside it.
    it("shows a person's own name with the token's unique name under it", () => {
        const named = read(LISTED.length - 1);
        const row = tokensOf(named)[0];
        expect(row.own_name).not.toBe("");
        const markup = drawnList(named);
        const own = markup.match(/data-testid="token-own-name"[^>]*>([^<]*)</)?.[1];
        expect(own).toBe(row.own_name);
        const unique = markup.slice(markup.indexOf('data-testid="token-unique"'));
        expect(words(unique.slice(unique.indexOf(">") + 1, unique.indexOf("</div>")))).toBe(row.token_name);
        // And a token with no name of the person's own: its unique name alone.
        expect(drawnList(read(0))).not.toContain("token-own-name");
    });

    const grouped = (folded: boolean, searchable = false) => {
        const one = read(1);
        const row = tokensOf(one)[0];
        const other = { ...row, token: { ...row.token, id: 9, issuer: "#lahl5g6q6hxia" }, token_name: "#lahl5g6q6hxia.gold", route: "/token/9" };
        return {
            ...one,
            by_issuer: true,
            searchable,
            groups: [
                { issuer: row.token.issuer, folded, tokens: [row] },
                { issuer: "#lahl5g6q6hxia", folded: false, tokens: [other] },
            ],
        };
    };

    it("draws each issuer's group under its issuer, whole, and none of a folded group's tokens", () => {
        const open = drawnList(grouped(false));
        expect(open).toContain('aria-pressed="true"');
        expect([...open.matchAll(/data-issuer="([^"]*)"/g)].map((m) => m[1])).toEqual(["psi", "#lahl5g6q6hxia"]);
        // (Each with its mark, whole, marked as a name: a readable one, and
        // one the host has no spelling for, as the text of its number.)
        expect(open).toContain('<b class="font-medium" data-name="true">@psi</b>');
        expect(open).toContain('<b class="font-medium" data-name="true">@#lahl5g6q6hxia</b>');
        expect(open.match(/aria-expanded="true"/g)).toHaveLength(2);
        expect(open.match(/data-testid="token-row"/g)).toHaveLength(2);

        const folded = drawnList(grouped(true));
        expect(folded).toContain('aria-expanded="false"');
        expect(folded.match(/data-testid="token-row"/g)).toHaveLength(1);
        expect(folded).toContain('href="/token/9"');
        expect(folded).not.toContain('href="/token/1"');
    });

    // FAULT: a fold pressed on what a search found. The searched answer
    // shows every group open whatever was folded, so the press would send
    // "fold this group": kept by the plugin, changing nothing on the
    // screen, and found folded when the box is emptied.
    it("offers no fold on what a search found: the plugin says the answer is one", () => {
        const found = drawnList({ ...grouped(false, true), searched: true });
        expect(found).not.toContain('data-testid="issuer-fold"');
        expect(found).not.toContain("aria-expanded");
        expect(found.match(/data-testid="issuer-head"/g)).toHaveLength(2);
        // (The heads still say whose the tokens are, and every token found is drawn.)
        expect(found).toContain('<b class="font-medium" data-name="true">@psi</b>');
        expect(found).toContain('<b class="font-medium" data-name="true">@#lahl5g6q6hxia</b>');
        expect(found.match(/data-testid="token-row"/g)).toHaveLength(2);
        // The same list not searched: each head is the button that folds it.
        const whole = drawnList(grouped(false, true));
        expect(whole.match(/data-testid="issuer-fold"/g)).toHaveLength(2);
        expect(whole).not.toContain('data-testid="issuer-head"');
    });

    it("has the box to find a token in only where the plugin says the list is long enough", () => {
        expect(drawnList(grouped(false))).not.toContain("Find a token");
        const long = drawnList(grouped(false, true));
        expect(long).toContain('placeholder="Find a token"');
        expect(long).toContain('aria-label="Find a token"');
    });

    it("says what the plugin says where nothing matches, and nothing of its own", () => {
        const none = { ...read(1), groups: [], searchable: true, no_match: "No token of yours matches." };
        expect(words(drawnList(none))).toContain("No token of yours matches.");
        expect(words(drawnList(none))).not.toContain("You have no tokens yet");
        const empty = { ...none, searchable: false, no_match: "" };
        expect(words(drawnList(empty))).toContain("You have no tokens yet");
        // (One token: nothing to arrange or to group.)
        expect(drawnList(read(1))).not.toContain('data-testid="arrange"');
        expect(drawnList(grouped(false))).toContain('data-testid="arrange"');
    });
});

describe("what a row's action asks, as the plugin lays it out", () => {
    it("reads every form of the cases", () => {
        const forms = (cases.forms as unknown as { name: string; form: unknown }[]).filter((f) =>
            f.name.startsWith("a row's action"),
        );
        expect(forms.length).toBeGreaterThanOrEqual(8);
        for (const f of forms) {
            const form = zForm.parse(f.form);
            expect(form.title).not.toBe("");
            expect(form.action).not.toBe("");
        }
    });

    // FAULT: a name shown with the capitals typed, when what is stored
    // (and what the plugin reads) has none: "Savings" is the account
    // "savings", and the form must say so as it is typed.
    it("shows a name in lower case as it is typed, and nothing else changed", () => {
        const draft = { kind: "move", option: "" };
        expect(withTyped(draft, "name", "Savings")).toMatchObject({ name: "savings" });
        expect(withTyped(draft, "other", "RENT-2027")).toMatchObject({ other: "rent-2027" });
        expect(withTyped(draft, "tag", "Holiday-Fund")).toMatchObject({ tag: "holiday-fund" });
        // What is no name is not made one: it goes to the plugin as typed
        // (in lower case), and the plugin's sentence refuses it.
        expect(withTyped(draft, "name", "My Savings")).toMatchObject({ name: "my savings" });
        // A memo, an amount, an account are as typed.
        expect(withTyped(draft, "memo", "For Bob")).toMatchObject({ memo: "For Bob" });
        expect(withTyped(draft, "token", "3")).toMatchObject({ token_text: "3" });
        expect(withTyped(draft, "type", "16")).toMatchObject({ type_text: "16" });
    });
});
