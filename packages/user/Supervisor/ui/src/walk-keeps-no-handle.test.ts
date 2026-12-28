// @vitest-environment node
// WHAT A WALK KEEPS OF AN ADDRESS (e2e/signup-steps.mjs `noHandle`). The sign-in page hands the vault's own page the
// handle of what a passkey unlocked as the `pk` mark of that page's address. A walk's record of a tab's addresses and
// of a window's requests, and what it prints of an address where a step fails, go through this one function: a fixed
// word stands in the place of that mark's value, and the rest of the address is as it was.
import { expect, test } from "vitest";

const walks = async () => (await import(/* @vite-ignore */ new URL("../e2e/signup-steps.mjs", import.meta.url).href)) as { HANDLE_NOT_KEPT: string; noHandle(address: unknown): string };
/** A handle as the vault makes them: 48 characters of hex. (Made here; it names nothing.) */
const HANDLE = "0123456789abcdef".repeat(3);
const VAULT_PAGE = "https://vault.example.test/grant.html";

test("THE HANDLE IS NOT KEPT, wherever its mark stands among the others, and every other mark is as it was", async () => {
    const { HANDLE_NOT_KEPT, noHandle } = await walks();
    for (const marks of [`pk=${HANDLE}&account=alice&app=home`, `account=alice&pk=${HANDLE}&app=home`, `account=alice&app=home&pk=${HANDLE}`]) {
        const kept = noHandle(`${VAULT_PAGE}?${marks}`);
        expect(kept).not.toContain(HANDLE);
        expect(kept).toBe(`${VAULT_PAGE}?${marks.replace(HANDLE, HANDLE_NOT_KEPT)}`);
    }
});

test("WHAT FOLLOWS THE MARK IS KEPT: the marks after it, and all that follows `#`, a text there that reads as the mark does too", async () => {
    const { HANDLE_NOT_KEPT, noHandle } = await walks();
    expect(noHandle(`${VAULT_PAGE}?account=alice&pk=${HANDLE}&app=home&owner=0#vg=sealed&pk=stays`)).toBe(`${VAULT_PAGE}?account=alice&pk=${HANDLE_NOT_KEPT}&app=home&owner=0#vg=sealed&pk=stays`);
});

test("ONLY THAT MARK: the marks whose names begin as it does are as they were, and an address without it, or text that is no address, comes back as it is", async () => {
    const { noHandle } = await walks();
    for (const same of [
        "https://supervisor.example.test/sign-in.html?pk_error=failed&pk_message=The%20passkey%20has%20to%20be%20used%20again.&pk_state=abc&app=home",
        "https://supervisor.example.test/sign-in.html?app=home&path=%2F#pkg=sealed",
        `${VAULT_PAGE}?account=alice&app=home`,
        "about:blank",
        "",
    ])
        expect(noHandle(same)).toBe(same);
});
