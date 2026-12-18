// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// ../../client-plugin/tests/live.rs). Nothing is text on the way: the REAL
// prepared queries are used here (by their files: the page's other tests
// play the queries, vitest.config.mts), and the plugin is a stub that hands
// on the fixture's bytes.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { contactQuery } from "../generated/contact.pql";
import { contactsQuery } from "../generated/contacts.pql";
import { permissionsQuery } from "../generated/permissions.pql";
import { statusQuery } from "../generated/status.pql";
import { watchLive, written } from "./live";
import type { Contact, ContactsPlugin, LiveItem, Status } from "./plugin";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

/** A plugin that records the live queries opened and lets the test hand them items. */
const stub = () => {
    const opened: { query: Uint8Array; onItem: (item: LiveItem) => void }[] = [];
    const plugin = {
        call: async () => null,
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            opened.push({ query, onItem });
            return () => undefined;
        },
        state: () => ({ status: "live", reason: "", user: "alice", service: "contacts", session: 1 }),
        onState: () => () => undefined,
        onSession: () => () => undefined,
    } as unknown as ContactsPlugin;
    return { plugin, opened };
};
const item = (name: string): LiveItem => ({ block: 0, pending: false, followed: true, answer: fixture(name) });

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared (a field renamed on
    // one side, a variable in another order).
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(statusQuery.request({}))).toBe(hex(fixture("status.request")));
        expect(hex(contactsQuery.request({ first: 20, prefix: "" }))).toBe(hex(fixture("contacts.request")));
        expect(hex(contactQuery.request({ account: "bob" }))).toBe(hex(fixture("contact.request")));
        expect(hex(permissionsQuery.request({}))).toBe(hex(fixture("permissions.request")));
    });

    // THE FAULTS THIS CATCHES: an answer read as another record than the plugin packed (a note drawn as a
    // nickname); the 64-bit time a contact was added not drawn as a date; a later answer not replacing the one
    // shown; nobody's failure read as an empty list.
    it("reads the plugin's answers as the records the page draws, and the next answer replaces the one before", () => {
        const { plugin, opened } = stub();
        let told = 0;
        const list = watchLive(plugin, "contacts", contactsQuery, { first: 20, prefix: "" }, "alice", () => void told++);
        expect(list.read().data).toBeUndefined();
        opened[0].onItem(item("contacts.answer"));
        const rows = written(list.read().data?.contacts?.rows) as Contact[];
        expect(rows).toEqual([{ account: "bob", nickname: "Buddy", note: "", added_at: 1796947200, display_name: "Robert B.", avatar: "", bio: "" }]);
        expect([list.read().data?.user, list.read().data?.contacts?.more, list.read().error]).toEqual(["alice", false, undefined]);
        // Another view of this device added carol: the plugin's next answer, with nothing asked.
        opened[0].onItem(item("contacts.added.answer"));
        expect((written(list.read().data?.contacts?.rows) as Contact[]).map((row) => row.account)).toEqual(["bob", "carol"]);
        expect(told).toBe(2);
        expect(opened.length).toBe(1);
        // Nobody signed in at the same client: an answer that names another account ("") is shown to nobody.
        opened[0].onItem(item("contacts.nobody.answer"));
        expect(list.read().data).toBeUndefined();
        list.stop();

        const status = watchLive(plugin, "status", statusQuery, {}, "alice", () => undefined);
        opened[1].onItem(item("status.answer"));
        expect(written(status.read().data?.status) as Status).toEqual({ contacts: 1, profiles_on: true, profiles_refused: false, waiting: 0 });
        status.stop();

        const one = watchLive(plugin, "contact", contactQuery, { account: "bob" }, "alice", () => undefined);
        opened[2].onItem(item("contact.answer"));
        expect((written(one.read().data?.contact) as Contact).nickname).toBe("Buddy");
        one.stop();

        const permissions = watchLive(plugin, "permissions", permissionsQuery, {}, "alice", () => undefined);
        opened[3].onItem(item("permissions.answer"));
        expect(permissions.read().data?.permissions).toEqual([]);
        permissions.stop();
    });
});
