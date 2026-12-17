import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";

import cases from "../../../client-plugin/tests/view-cases.json";
import { figuresOf, piecesOf, rowsOf, zForm, zGroups } from "../lib/groups";
import { BalanceGroups, GroupNotes, GroupTitle } from "./balance-groups";
import { TokenList } from "./token-list";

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

describe("one token's balances in three groups, as the plugin answers them", () => {
    it("has the cases of every kind of row", () => {
        expect(GROUPS.length).toBeGreaterThanOrEqual(16);
        expect(FIGURES.length).toBeGreaterThanOrEqual(14);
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

describe("the list of tokens, as the plugin answers it", () => {
    it.each(FIGURES.map((c) => [c.name, c] as const))("shows the three figures of: %s", (_, c) => {
        const { rows } = figuresOf({ edges: [{ node: c.row }], pageInfo: { hasNextPage: false } });
        const markup = renderToStaticMarkup(
            <MemoryRouter>
                <TokenList user="alice" rows={rows} />
            </MemoryRouter>,
        );
        const text = words(markup);
        for (const said of c.says) expect(text).toContain(words(said));
        // Always the three, under the plugin's labels, in its order.
        expect([...markup.matchAll(/data-figure="([^"]*)"/g)].map((m) => m[1])).toEqual([
            "yours",
            "held-for-you",
            "held-by-you",
        ]);
        expect(markup).toContain(`href="/token/${rows[0].token.id}"`);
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
});
