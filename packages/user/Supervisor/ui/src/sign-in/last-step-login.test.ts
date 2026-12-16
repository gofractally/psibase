// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";

// The page-load step (last-step.ts `submitting`) on a return from the vault's own page.
const BACK = "https://supervisor.psibase.localhost/sign-in.html?app=wallet&path=%2F";
const KEY = "psibase.sign-in.hand-over.v1";
const record = (over: Record<string, unknown> = {}) => ({
    token: "T",
    exp: Math.floor(Date.now() / 1000) + 600,
    visitorOnly: true,
    app: "wallet",
    path: "/",
    at: Date.now() - 2_000,
    action: "https://wallet.psibase.localhost/common/enter",
    entering: true,
    again: false,
    back: BACK,
    ...over,
});

const load = async (kept: unknown): Promise<{ submitting: boolean; posted: string[] }> => {
    vi.resetModules();
    window.sessionStorage.clear();
    window.sessionStorage.setItem(KEY, JSON.stringify(kept));
    (window as unknown as { happyDOM: { setURL: (u: string) => void } }).happyDOM.setURL(`${BACK}&vg=1#vg=SEALED.s1`);
    const posted: string[] = [];
    const submit = vi.spyOn(HTMLFormElement.prototype, "submit").mockImplementation(function (this: HTMLFormElement) {
        posted.push(this.action);
    });
    const { submitting } = await import("./last-step");
    submit.mockRestore();
    return { submitting, posted };
};

afterEach(() => window.sessionStorage.clear());

describe("back from the vault's own page, before anything else of the page runs", () => {
    it("the session is posted at once where nothing more is to be done (as it was), and the record is gone", async () => {
        const { submitting, posted } = await load(record());
        expect(submitting).toBe(true);
        expect(posted).toHaveLength(1);
        expect(posted[0]).toContain("https://wallet.psibase.localhost/common/enter");
        expect(window.sessionStorage.getItem(KEY)).toBeNull();
    });

    it("nothing is posted where the app's sign-in is still to be taken: the record stays for the page to take it by", async () => {
        const { submitting, posted } = await load(record({ login: true, account: "alice7" }));
        expect(submitting).toBe(false);
        expect(posted).toEqual([]);
        expect(JSON.parse(window.sessionStorage.getItem(KEY) ?? "null")).toMatchObject({ login: true, account: "alice7" });
    });
});
