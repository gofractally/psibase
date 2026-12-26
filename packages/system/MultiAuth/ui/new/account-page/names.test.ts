// THE SHARED ACCOUNT'S HOOKS MODULE (../src/account-hooks.js) AND WHAT ACCOUNTS ARE CALLED (long names,
// gofractally/psibase#2608, #2718 item 8). The service's plugin says an account of an action's packed arguments
// (`describe`) as the text of its number, which is no name where the name does not fit the number: `#` and 13
// characters. The module asks the client plugin for names (`names`: one call, each account answered by its name, and
// by the same name whichever of its texts it came as), and what an action would do is shown with names: its title,
// its lines, its cautions; never in what somebody wrote.
// (What the READS answer names accounts already, in the browser: the host writes an account of a compiled answer by
// its name, packages/user/Supervisor/ui/src/host/pql.ts. So the action a page hands `describe` says its sender by
// name, and what a read answers is held against what the page holds as it stands: ./names-page.test.ts draws the
// page over this module so.)
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, describe, expect, it } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../src/account-hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

/** The accounts the host can name, by the text of their numbers. */
const NAMES: Record<string, string> = { "#nocuqinptieqa": "tkpklnzl", "#kqeh35ftkuwaa": "our-team-of-2026-treasur", "#lahl5g6q6hxia": "tkbznonku", "#mmmmmmmmmmmma": "late-team-2026" };
const [PERSON, TEAM, OTHER] = ["#nocuqinptieqa", "#kqeh35ftkuwaa", "#lahl5g6q6hxia"];
/** An account that is no row of the Accounts service: the host has no name for it. */
const NAMELESS = "#zzzzzzzzzzzza";

/** Every `names` the module asked: the accounts of each call. */
let asked: string[][] = [];
/** The client plugin's `names`, as that plugin answers it. */
const plugin = (names: (accounts: string[]) => any = (accounts) => accounts.map((account) => NAMES[account] ?? account)) => {
    world.read = async (method, args) => {
        if (method !== "names") return undefined;
        asked.push([...(args.accounts as string[])]);
        return names(args.accounts as string[]);
    };
};
const sorted = (texts: string[]) => [...texts].sort();

beforeEach(() => {
    asked = [];
    world.preLoadPlugins = async () => {};
    plugin();
});

const line = (name: string, value: string, over: Record<string, unknown> = {}) => ({ name, value, now: undefined, change: "", label: "", labelNow: undefined, ...over });
/** An action of the team's, as a page has it of a read: its sender by name. */
const ACTION = { sender: "our-team-of-2026-treasur", service: "auth-multi", method: "setRecord", rawData: new Uint8Array([1, 2, 3]) };
/** What the plugin's `describe` answers of a change of the team's people: every account as the text of its number. */
const DESCRIBED = {
    known: true,
    title: `Change who controls ${TEAM}: 3 of 3, 3 listed, public`,
    sections: [
        {
            title: "People",
            lines: [
                line("prod", "Approve"),
                // (Somebody the change would add, with a label somebody wrote.)
                line(PERSON, "Approve", { now: "Not in it", change: "added", label: `${OTHER} asked for it`, labelNow: `${OTHER}` }),
                line(`${OTHER} with Key …9f3a`, "Approve"),
                line(NAMELESS, "View"),
                line("Keys", "None"),
            ],
        },
        { title: "Invited", lines: [line(PERSON, "Approve", { change: "added" })] },
        { title: "Rules", lines: [line("Named by", OTHER, { now: "Its own list", change: "changed" }), line("To send", "3 of 3", { now: `As ${OTHER} set it`, change: "changed" })] },
    ],
    cautions: [`${TEAM} would be public. It is meant for an audit.`],
    quoted: `pay ${PERSON} back`,
    says: undefined,
    compared: true,
};
const describing = (answer: any = DESCRIBED) => {
    world.functionCall = async () => structuredClone(answer);
};

describe("what an action would do says accounts by name", () => {
    it("in its title, its lines and its cautions, with ONE asking for all of them; what somebody wrote is left as written", async () => {
        describing();
        const told = await hooks.describe(ACTION);
        expect(told.title).toBe("Change who controls our-team-of-2026-treasur: 3 of 3, 3 listed, public");
        expect(told.sections[0].lines.map((l: any) => l.name)).toEqual(["prod", "tkpklnzl", "tkbznonku with Key …9f3a", NAMELESS, "Keys"]);
        expect(told.sections[1].lines.map((l: any) => l.name)).toEqual(["tkpklnzl"]);
        expect(told.sections[2].lines.map((l: any) => [l.value, l.now])).toEqual([
            ["tkbznonku", "Its own list"],
            ["3 of 3", "As tkbznonku set it"],
        ]);
        expect(told.cautions).toEqual(["our-team-of-2026-treasur would be public. It is meant for an audit."]);
        // THEIR words: a label and a reason are whoever wrote them's, and are shown as they wrote them.
        expect([told.sections[0].lines[1].label, told.sections[0].lines[1].labelNow, told.quoted]).toEqual([`${OTHER} asked for it`, OTHER, `pay ${PERSON} back`]);
        // One asking, for each account once.
        expect(asked.map(sorted)).toEqual([sorted([TEAM, PERSON, OTHER, NAMELESS])]);
    });

    it("asks for no names where the plugin names nobody by a number", async () => {
        // (A longer word that only begins as the text of a number does is not one.)
        const plain = { ...structuredClone(DESCRIBED), title: "Change who controls larimer1: 2 of 3", sections: [{ title: "People", lines: [line("alice", "Approve"), line(`${TEAM}2`, "View"), line("Keys", "None")] }], cautions: [] };
        describing(plain);
        const told = await hooks.describe({ ...ACTION, sender: "larimer1" });
        expect(told.sections).toEqual(plain.sections);
        expect(asked).toEqual([]);
    });

    it("leaves an account the host cannot name as the service says it, and names the others", async () => {
        describing({ ...structuredClone(DESCRIBED), title: `Invite people to ${NAMELESS}`, sections: [{ title: "Invited", lines: [line(NAMELESS, "View"), line(PERSON, "Approve")] }], cautions: [] });
        const told = await hooks.describe({ ...ACTION, sender: NAMELESS });
        expect([told.title, ...told.sections[0].lines.map((l: any) => l.name)]).toEqual([`Invite people to ${NAMELESS}`, NAMELESS, "tkpklnzl"]);
    });

    it("shows what the service says as it came where the plugin gives no names at all: the action is described all the same", async () => {
        describing();
        plugin(() => {
            throw new Error("this host names no account");
        });
        const told = await hooks.describe(ACTION);
        expect(told).toMatchObject({ title: DESCRIBED.title, unknown: false, cautions: DESCRIBED.cautions });
        expect(told.sections[0].lines.map((l: any) => l.name)).toEqual(DESCRIBED.sections[0].lines.map((l) => l.name));
    });

    it("and `nameOf` then gives the page the names that description learned", async () => {
        const late = "#mmmmmmmmmmmma";
        describing({ ...structuredClone(DESCRIBED), title: `Invite people to ${late}`, sections: [], cautions: [] });
        expect(hooks.nameOf(late)).toBe(late);
        await hooks.describe({ ...ACTION, sender: "late-team-2026" });
        expect(asked).toEqual([[late]]);
        expect(hooks.nameOf(late)).toBe("late-team-2026");
        // (A name is its own.)
        expect(hooks.nameOf("alice")).toBe("alice");
    });
});
