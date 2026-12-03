// THE CASES EVERY VIEW OF THE WALLET IS HELD TO:
// client-plugin/tests/view-cases.json, made by the plugin's own tests from
// the plugin's own functions (never edited by hand). The terminal view
// draws each and must show every text of its `says`
// (cli-view/tests/screen.rs); this holds the page to the same file: each
// case's record is drawn with the page's own components, and every text
// of `says` must be in what a person reads there; where rows of several
// tokens are listed together, the token's name too (`says_among_tokens`).
// `not_held_yet` (words still to be chosen) is required of no view. The
// page computes none of these words.
import type {
    AccountRow,
    ActivityRow,
    Home,
    Liveness,
    WaitingRow,
} from "@/lib/plugin";
import type { ReactElement } from "react";

import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";

import { Actions } from "@/components/actions";
import { ActivityEntry } from "@/components/activity-entry";
import { HeldRow } from "@/components/held-row";
import { LiveIndicator } from "@/components/live-indicator";
import { NOT_SIGNED_IN, SignInCard } from "@/components/sign-in-card";
import { TokenFigures } from "@/components/token-figures";
import {
    Banner,
    Summary,
    TokenList,
    isBalance,
    tokenRows,
} from "@/components/token-list";
import { Waiting } from "@/components/waiting-row";

// The sign-in card's button is a navigation the shared library makes
// through the supervisor: not part of what is drawn.
vi.mock("@shared/hooks/use-connect-account", () => ({
    useConnectAccount: () => ({ mutate: () => {}, isPending: false }),
}));

type Case<R> = {
    name: string;
    row: R;
    /** Shown wherever the case is drawn. */
    says: string[];
    /** The token's name: shown where rows of several tokens are listed. */
    says_among_tokens?: string[];
};
type Cases = {
    rows: (Case<AccountRow> & { group: string; route: string })[];
    waiting: Case<WaitingRow>[];
    activity: Case<ActivityRow>[];
    forms: unknown[];
    links: unknown[];
    said: { what: string; of: unknown; record: unknown; says: string[] }[];
};

const cases: Cases = JSON.parse(
    readFileSync(
        new URL("../../client-plugin/tests/view-cases.json", import.meta.url),
        "utf8",
    ),
);

const unescape = (text: string) =>
    text
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"')
        .replace(/&#x27;/g, "'")
        .replace(/&#39;/g, "'")
        .replace(/&amp;/g, "&");

/**
 * What a person reads of markup: the text between the tags, and what an
 * element says of itself when pointed at (`title`). A name's mark, a link
 * and bold are inside a sentence and leave no gap in it.
 */
const read = (html: string) =>
    unescape(
        html
            .replace(/<[^>]*\stitle="([^"]*)"[^>]*>/g, " $1 ")
            .replace(/<\/?(span|a|b)\b[^>]*>/g, "")
            .replace(/<[^>]*>/g, " ")
            .replace(/\s+/g, " "),
    );

const draw = (element: ReactElement) =>
    renderToStaticMarkup(<MemoryRouter>{element}</MemoryRouter>);

/** Every text of `says` is in what the page draws; `also`: and these. */
const shows = (
    html: string,
    c: { name: string; says: string[] },
    also: readonly string[] = [],
    except: readonly string[] = [],
) => {
    const text = read(html);
    for (const said of [...c.says, ...also]) {
        if (except.includes(said)) continue;
        expect(
            text.includes(said),
            `${c.name}: the page does not say ${JSON.stringify(said)} in ${JSON.stringify(text)}`,
        ).toBe(true);
    }
};

/** Every name the record lists is marked as an account's name, and no other. */
const marks = (html: string, names: readonly string[], name: string) => {
    const marked = [...html.matchAll(/data-account="([^"]+)"/g)].map(
        (m) => m[1],
    );
    expect([...new Set(marked)].sort(), name).toEqual([...names].sort());
    for (const tag of html.match(/<[^>]*data-account="[^"]*"[^>]*>/g) ?? [])
        expect(tag, name).toContain("account-name");
};

// WHAT THIS SLICE DOES NOT HOLD THE PAGE TO, and why. Each goes when the
// page's forms are the plugin's (slice 2) or its layout has the accounts
// (slice 3); until then the page does not offer these, and says nothing
// in their place.
// - The forms of the user's own sub-accounts: the page has no such form.
const NOT_OFFERED_YET = ["New account", "Put in", "Take out", "Say its name"];
// - `forms`, `links`, and of `said` the receipts and the outcome that is
//   not known: every WRITE is still the legacy plugin's, with its own
//   forms, link reader (lib/request-link.ts) and toasts.
const WRITES = ["receipt", "not-known"];

describe("the page says what the plugin says (client-plugin/tests/view-cases.json)", () => {
    it("of each of the user's accounts: on the token list and the token's screen (a balance), among what is kept elsewhere (the others)", () => {
        const rows = cases.rows;
        expect(rows.length).toBeGreaterThanOrEqual(13);
        for (const c of rows) {
            const { row } = c;
            if (isBalance(row)) {
                const home = { empty: "", user: "alice" } as Home;
                const html =
                    draw(<TokenList home={home} rows={tokenRows([row])} />) +
                    draw(<TokenFigures balance={row} onChange={() => {}} />) +
                    draw(<Actions tokenId={row.token.id} />);
                // The list is of every token: the token's name is on it.
                shows(html, c, c.says_among_tokens, NOT_OFFERED_YET);
                // Its totals stand on the token's own screen, each as a
                // figure and what it is a total of.
                const figures = read(
                    draw(<TokenFigures balance={row} onChange={() => {}} />),
                );
                // (The figure is a line of its own above its words.)
                for (const total of row.totals ?? [])
                    expect(figures, c.name).toContain(
                        `${total.figure}${total.what}`,
                    );
                expect(html, c.name).toContain(`href="/token/${row.token.id}"`);
                continue;
            }
            const sites = row.keeper
                ? { [row.keeper]: `https://${row.keeper}.example` }
                : undefined;
            const html = draw(
                <HeldRow
                    row={row}
                    showToken
                    sites={sites}
                    onWithdraw={() => {}}
                />,
            );
            shows(html, c, c.says_among_tokens, NOT_OFFERED_YET);
            marks(html, row.shown.names, c.name);
            // On one token's own screen: the figure, without the name again.
            shows(
                draw(
                    <HeldRow
                        row={row}
                        showToken={false}
                        sites={sites}
                        onWithdraw={() => {}}
                    />,
                ),
                c,
                [],
                NOT_OFFERED_YET,
            );
            expect(html, c.name).toContain(`data-route="${c.route}"`);
            if (row.keeper) {
                // A type's NUMBER is not shown: the words for a keeper's
                // kind of account are still to be chosen (`not_held_yet`).
                expect(read(html), c.name).not.toMatch(/account type|\b16\b/);
                // Who keeps it is said, and an app's name leads to its site.
                expect(read(html), c.name).toContain(c.group);
                expect(html, c.name).toContain(
                    `href="https://${row.keeper}.example"`,
                );
            }
            // Under its token on the list, too: nothing of the user's is
            // anywhere but there.
            const balance = cases.rows.find(
                (other) =>
                    isBalance(other.row) && other.row.token.id === row.token.id,
            )!.row;
            const list = read(
                draw(
                    <TokenList
                        home={{ empty: "", user: "alice" } as Home}
                        rows={tokenRows([balance, row])}
                    />,
                ),
            );
            expect(list, c.name).toContain(row.shown.figure);
            expect(list, c.name).toContain(
                row.keeper ? c.group : row.shown.what,
            );
        }
    });

    it("of each transfer that waits: its sentence, its amount, what there is to know, a button for each thing to do, the memo as written", () => {
        const rows = cases.waiting;
        expect(rows.length).toBeGreaterThanOrEqual(4);
        for (const c of rows) {
            const html = draw(
                <Waiting row={c.row} showToken onAction={() => {}} />,
            );
            shows(html, c, c.says_among_tokens);
            shows(
                draw(
                    <Waiting
                        row={c.row}
                        showToken={false}
                        onAction={() => {}}
                    />,
                ),
                c,
            );
            // The names the row lists are marked; a name inside the memo
            // is not one of them and stays as written.
            marks(html, c.row.shown.names, c.name);
            const buttons = [...html.matchAll(/<button[^>]*>([^<]*)</g)].map(
                (m) => unescape(m[1]),
            );
            expect(buttons, c.name).toEqual(
                c.row.shown.actions.map((action) => action.label),
            );
        }
    });

    it("of each movement: its sentence with the accounts it names marked, its figure with its sign, the memo as written", () => {
        const rows = cases.activity;
        expect(rows.length).toBeGreaterThanOrEqual(50);
        for (const c of rows) {
            const html = draw(
                <ul>
                    <ActivityEntry row={c.row} showToken />
                </ul>,
            );
            shows(html, c, c.says_among_tokens);
            marks(html, c.row.names, c.name);
            shows(
                draw(
                    <ul>
                        <ActivityEntry row={c.row} showToken={false} />
                    </ul>,
                ),
                c,
            );
            if (c.row.memo) expect(read(html), c.name).toContain(c.row.memo);
        }
    });

    it("of the wallet as a whole: the head of the first screen, to somebody signed in and to nobody; and whether it is kept current", () => {
        const said = cases.said;
        const drawn = said.filter((c) => !WRITES.includes(c.what));
        expect(drawn.length).toBeGreaterThanOrEqual(12);
        for (const c of drawn) {
            const name = `${c.what}: ${JSON.stringify(c.of)}`;
            if (c.what === "liveness") {
                const liveness = c.record as Liveness;
                const html = draw(<LiveIndicator liveness={liveness} />);
                shows(html, { name, says: c.says });
                // The pill itself is the plugin's one or two words.
                expect(html, name).toMatch(
                    new RegExp(`>${liveness.label}</span>$`),
                );
                continue;
            }
            expect(c.what, name).toBe("home");
            const home = c.record as Home;
            const html = home.user
                ? draw(<Summary home={home} />) +
                  draw(<Banner home={home} />) +
                  (home.empty
                      ? draw(<TokenList home={home} rows={[]} />)
                      : "") +
                  draw(<LiveIndicator liveness={home.liveness} />)
                : // Nobody: the page does not start the plugin to be told
                  // what to say (a visitor's page loads no client plugin),
                  // so the card says the page's own copy of the sentence,
                  // which this holds to the plugin's.
                  draw(<SignInCard said={NOT_SIGNED_IN} />) +
                  draw(<LiveIndicator liveness={home.liveness} />);
            if (!home.user) expect(NOT_SIGNED_IN, name).toBe(home.empty);
            // Beside the banner: how many others wait, after its hint.
            if (home.banner_more)
                expect(read(html), name).toContain(
                    `${home.banner_hint}. ${home.banner_more}`,
                );
            shows(html, { name, says: c.says });
            marks(html, home.names, name);
        }
        // Nothing of `said` is left out but what a write says.
        expect([...new Set(said.map((c) => c.what))].sort()).toEqual(
            ["home", "liveness", ...WRITES].sort(),
        );
    });
});
