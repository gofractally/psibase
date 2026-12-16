// @vitest-environment happy-dom
//
// Config's Packages page, drawn over its hooks mocked at their API: what each row says of a package that is
// installed, given the file it was installed from (the chain's record) and the file the node offers (its index).
//
// THE FAULT THIS HOLDS OFF: a changed package at the same version shows "Up to date" with its button off. Every
// build makes its packages at one version, so the version alone cannot tell a chain that is behind.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Packages } from "./packages";

const hash = (byte: number) => new Uint8Array(32).fill(byte);
const hex = (byte: number) => byte.toString(16).padStart(2, "0").repeat(32);
const pack = (name: string, version: string) => ({ name, version, scope: "network", description: `${name}'s words`, depends: [], accounts: [], services: [], exports: [] });

let installed: unknown[] = [];
let offered: unknown[] = [];
/** Each list of names the page asked to have resolved (a press of a row's button). */
const asked: string[][] = [];
vi.mock("@/hooks/use-installed-packages", () => ({ useInstalledPackages: () => ({ data: installed, isLoading: false }) }));
vi.mock("@/hooks/use-available-packages", () => ({ useAvailablePackages: () => ({ data: offered, isLoading: false }) }));
vi.mock("@/hooks/use-install-packages", () => ({
    useInstallPackages: () => ({ mutateAsync: async () => undefined, isPending: false }),
    resolveRequiredPackageNames: async (names: string[]) => (asked.push(names), names),
}));
vi.mock("@/hooks/use-set-sources", () => ({ useSetAccountSources: () => ({ mutateAsync: async () => undefined }) }));
vi.mock("@/hooks/use-sources", () => ({ useSources: () => ({ data: [] }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: Root | null = null;
const show = async () => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<Packages />));
    return host;
};
afterEach(() => {
    act(() => root?.unmount());
    root = null;
    document.body.innerHTML = "";
    asked.length = 0;
});

/** The row of a package: its button's words, whether it can be pressed, and the button. */
const row = (host: HTMLElement, name: string) => {
    const at = [...host.querySelectorAll("div.rounded-sm.border")].find((el) => el.firstElementChild?.firstElementChild?.textContent === name);
    const button = at?.querySelector("button") as HTMLButtonElement | undefined;
    return { says: button?.textContent?.trim(), off: button?.disabled, button };
};
const NOTE = "Some installed packages have changed since they were installed.";

describe("Config's Packages page, for a package installed at the version the node offers", () => {
    it('says "Up to date" (button off) when the file installed is the file offered, and no note', async () => {
        installed = [{ ...pack("Home", "0.29.0"), sha256: hash(0xaa) }];
        offered = [{ ...pack("Home", "0.29.0"), file: "Home.psi", sha256: hex(0xaa) }];
        const host = await show();
        expect(row(host, "Home")).toMatchObject({ says: "Up to date", off: true });
        expect(host.textContent).not.toContain(NOTE);
    });
    it('says "Update" (button on) when the file offered is another one, with the note; a press asks for that package', async () => {
        installed = [{ ...pack("Home", "0.29.0"), sha256: hash(0xaa) }, { ...pack("Vault", "0.29.0"), sha256: hash(0xcc) }];
        offered = [{ ...pack("Home", "0.29.0"), file: "Home.psi", sha256: hex(0xbb) }, { ...pack("Vault", "0.29.0"), file: "Vault.psi", sha256: hex(0xcc) }];
        const host = await show();
        const home = row(host, "Home");
        expect(home).toMatchObject({ says: "Update", off: false });
        expect(row(host, "Vault")).toMatchObject({ says: "Up to date", off: true });
        expect(host.textContent).toContain(NOTE);
        await act(async () => home.button!.click());
        expect(asked).toEqual([["Home"]]);
    });
    it('says "Update" when the record has no hash, or one that is not 32 bytes', async () => {
        installed = [{ ...pack("Home", "0.29.0") }, { ...pack("Vault", "0.29.0"), sha256: new Uint8Array(3) }];
        offered = [{ ...pack("Home", "0.29.0"), file: "Home.psi", sha256: hex(0xbb) }, { ...pack("Vault", "0.29.0"), file: "Vault.psi", sha256: hex(0) }];
        const host = await show();
        expect(row(host, "Home")).toMatchObject({ says: "Update", off: false });
        expect(row(host, "Vault")).toMatchObject({ says: "Update", off: false });
        expect(host.textContent).toContain(NOTE);
    });
    it("a higher version offered is an update by its number, without the note; a lower one in another file is not an update", async () => {
        installed = [{ ...pack("Home", "0.29.0"), sha256: hash(0xaa) }, { ...pack("Vault", "0.29.0"), sha256: hash(0xcc) }];
        offered = [{ ...pack("Home", "0.30.0"), file: "Home.psi", sha256: hex(0xbb) }, { ...pack("Vault", "0.28.0"), file: "Vault.psi", sha256: hex(0xdd) }];
        const host = await show();
        expect(row(host, "Home")).toMatchObject({ says: "Update", off: false });
        expect(row(host, "Vault").says).toBe("Rollback");
        expect(host.textContent).not.toContain(NOTE);
    });
});
