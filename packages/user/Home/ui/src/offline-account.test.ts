import { describe, expect, it } from "vitest";
import { offlineLogins } from "./offline-account";

const key = "home.offline.logins.v1";
const game = { app: "cryptopoly", name: "Cryptopoly" };
const marker = "home.offline.cryptopoly.v1";
function fixture() {
    const rows = new Map<string, string>();
    const open = () => offlineLogins(() => ({
        getItem: (k) => rows.get(k) ?? null,
        setItem: (k, v) => { rows.set(k, v); },
        removeItem: (k) => { rows.delete(k); },
    }));
    return { rows, open, home: open() };
}

describe("Home offline profiles", () => {
    it("keeps all successful logins across switches and cold launches but ignores unanswered requests", () => {
        const { home, open, rows } = fixture();
        home.login("alice");
        home.register("alice", "alice", game, true);
        home.login(undefined);
        expect(open().snapshot()).toMatchObject({ account: "alice", apps: [game] });
        home.login("bob");
        home.register("alice", "alice", game, true);
        expect(rows.has(marker)).toBe(false);
        expect(open().snapshot()).toMatchObject({ paths: [["bob"], ["alice"]], account: "bob", apps: [] });
        home.login("alice");
        expect(open().snapshot()).toEqual({ paths: [["alice"], ["bob"]], selected: ["alice"], account: "alice", apps: [game] });
        expect(rows.has(marker)).toBe(false);
    });
    it("clears automatic opening at sign-out while retaining manually selectable profiles", () => {
        const { home, open, rows } = fixture();
        home.login("alice");
        home.register("alice", "alice", game, true);
        home.confirmed("alice", ["company"]);
        expect(home.snapshot().apps).toEqual([]);
        home.register("alice", "company", game, true);
        home.login(null);
        home.register("alice", "alice", game, true);
        home.confirmed("alice", ["stray"]);
        expect(rows.has(marker)).toBe(false);
        expect(open().snapshot()).toMatchObject({ account: null, apps: [], paths: [["alice","company"], ["alice"]] });
        home.select(["alice", "company"]);
        expect(home.snapshot()).toMatchObject({ account: "company", apps: [game] });
        expect(open().snapshot()).toMatchObject({ account: null, apps: [] });
    });
    it("keeps only valid confirmed role paths for the current login, without a role becoming a direct login", () => {
        const { home, open } = fixture();
        home.login("2-alice");
        home.confirmed("else", ["owner"]);
        home.confirmed("2-alice", ["a", "a"]);
        home.confirmed("2-alice", ["a", "b", "c", "d", "e", "f"]);
        home.confirmed("2-alice", ["a", "2-alice"]);
        home.confirmed("2-alice", ["x\n"]);
        home.confirmed("2-alice", ["--"]);
        home.confirmed("2-alice", ["team", "payroll"]);
        home.select(["payroll"]);
        expect(open().snapshot()).toMatchObject({ account: "payroll", paths: [["2-alice", "team", "payroll"], ["2-alice"]] });
    });
    it("retains an independent route to an effective account when a key or a role is removed", async () => {
        const { home, open } = fixture();
        home.login("alice");
        home.register("alice", "alice", game, true);
        home.confirmed("alice", ["x", "team"]);
        home.register("alice", "team", game, true);
        home.confirmed("alice", ["y", "team"]);
        home.login("bob");
        home.register("bob", "bob", game, true);
        home.confirmed("bob", ["team"]);
        await home.reconcile(async () => ({ alice: "usable", bob: "removed" }));
        expect(open().snapshot()).toMatchObject({ account: "team", selected: ["alice", "y", "team"], apps: [game] });
        home.forget(["alice", "y"]);
        expect(open().snapshot()).toMatchObject({ account: "team", selected: ["alice", "x", "team"], apps: [game] });
        home.forget(["alice"]);
        expect(open().snapshot()).toEqual({ account: null, selected: null, apps: [], paths: [] });
    });
    it("keeps a direct delegate after removing an acting route with the same endpoint", async () => {
        const { home, open } = fixture();
        home.login("team");
        home.register("team", "team", game, true);
        home.login("alice");
        home.confirmed("alice", ["team"]);
        await home.reconcile(async () => ({ team: "usable", alice: "removed" }));
        expect(open().snapshot()).toEqual({ account: "team", selected: ["team"], paths: [["team"]], apps: [game] });
    });
    it("never invents connected profiles or prunes on unavailable, empty or stale answers", async () => {
        const { home, open } = fixture();
        home.login("alice");
        await home.reconcile(async () => ({}));
        await home.reconcile(async () => ({ alice: "unknown", stranger: "usable" }));
        await home.reconcile(async () => { throw Error("locked"); });
        expect(open().snapshot().paths).toEqual([["alice"]]);
        await home.reconcile(async () => {
            open().login("bob");
            return { alice: "removed" };
        });
        expect(open().snapshot().paths).toEqual([["bob"], ["alice"]]);
    });
    it("clears only the affected login's shortcut on app removal or a missing shell", () => {
        const { home, open } = fixture();
        for (const name of ["alice", "bob"]) {
            home.login(name);
            home.register(name, name, game, true);
        }
        home.installed("bob", []);
        expect(open().snapshot().apps).toEqual([]);
        home.select(["alice"]);
        expect(home.snapshot().apps).toEqual([game]);
        home.missing(game.app, home.snapshot().selected);
        expect(home.snapshot().apps).toEqual([]);
    });
    it("scopes multiple shortcuts to the active login and confirmed identity", () => {
        const { home, open } = fixture();
        const notes = { app: "notes", name: "Notes" };
        home.login("alice");
        home.register("alice", "alice", game, true);
        home.register("alice", "alice", notes, true);
        home.register("alice", "alice", notes, true);
        home.register("alice", "alice", { app: "home", name: "Fake" }, true);
        home.register("bob", "alice", { app: "other", name: "Other" }, true);
        expect(open().snapshot().apps).toEqual([game, notes]);
        home.confirmed("alice", ["team"]);
        home.register("alice", "alice", game, true);
        expect(open().snapshot().apps).toEqual([]);
        home.register("alice", "team", notes, true);
        home.confirmed("alice", []);
        home.register("alice", "alice", notes, false);
        expect(open().snapshot().apps).toEqual([game]);
        home.select(["alice", "team"]);
        expect(home.snapshot().apps).toEqual([notes]);
        home.installed("alice", [game]);
        expect(home.snapshot().apps).toEqual([]);
        expect(open().snapshot().apps).toEqual([game]);
    });
    it("removes the shared IDE workspace on switch or sign-out", () => {
        const { home } = fixture();
        const ide = { app: "pside", name: "PsiDE" };
        home.login("alice");
        home.register("alice", "alice", ide, true);
        home.login("bob");
        home.select(["alice"]);
        expect(home.snapshot().apps).toEqual([]);
        home.login("alice");
        home.register("alice", "alice", ide, true);
        home.login(null);
        home.select(["alice"]);
        expect(home.snapshot().apps).toEqual([]);
    });
    it("filters malformed storage before constructing an origin or disclosing a profile", () => {
        const { rows, home } = fixture();
        const apps = ["../vault", "home", "vault.evil", "a\nb", "2", "//other", "foo:44"].map((app) => ({
            app, name: "Fake", login: "alice", account: "alice",
        }));
        rows.set(key, JSON.stringify({ paths: [["alice"]], active: ["alice"], apps }));
        expect(home.snapshot().apps).toEqual([]);
    });
    it("retires only the evicted guest shortcut, then clears legacy state on sign-out", () => {
        const { home, rows } = fixture();
        rows.set(marker, "1");
        rows.set("home.offline.pside.v1", "1");
        home.missing("pside", null);
        expect(home.snapshot().apps).toEqual([game]);
        home.login(null);
        expect(home.snapshot().apps).toEqual([]);
    });
    it("shows only guest data for a legacy shortcut, and treats malformed or unavailable storage as empty", () => {
        const { rows, open } = fixture();
        rows.set(marker, "1");
        expect(open().snapshot()).toMatchObject({ account: null, apps: [game] });
        for (const bad of ["{", "null", JSON.stringify({ active:["eve"], paths:[["alice","eve"]], ready:["eve"] })]) {
            rows.set(key, bad);
            expect(open().snapshot()).toEqual({ account:null, paths:[], selected:null, apps:[] });
        }
        const home = offlineLogins(() => { throw Error("blocked"); });
        home.login("alice");
        expect(home.snapshot()).toMatchObject({ account:null, apps:[] });
    });
});
