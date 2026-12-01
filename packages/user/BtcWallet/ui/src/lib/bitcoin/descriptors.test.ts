import { describe, expect, it } from "vitest";

import { mockKeys } from "../keys-mock";
import { type AccountType, accountFromXpub, accountPath } from "./accounts";
import { BDK_NETWORK, accountDescriptors, descriptorKey } from "./descriptors";
import { NETWORKS, NETWORK_IDS } from "./networks";
import { testBdk } from "./testing";

const TYPES: AccountType[] = ["segwit", "taproot"];

describe("public descriptors from the vault's extended public keys", () => {
    it("writes wpkh and tr descriptors with a receive and a change chain", async () => {
        const net = NETWORKS.mainnet;
        const segwit = await mockKeys.xpub(accountPath("segwit", net));
        const taproot = await mockKeys.xpub(accountPath("taproot", net));
        expect(accountDescriptors("segwit", net, segwit)).toEqual({
            external: `wpkh(${segwit}/0/*)`,
            internal: `wpkh(${segwit}/1/*)`,
        });
        expect(accountDescriptors("taproot", net, taproot)).toEqual({
            external: `tr(${taproot}/0/*)`,
            internal: `tr(${taproot}/1/*)`,
        });
        // With the master key's fingerprint, the key carries its origin.
        expect(
            accountDescriptors("segwit", net, segwit, {
                fingerprint: "73c5da0a",
                path: accountPath("segwit", net),
            }).external,
        ).toBe(`wpkh([73c5da0a/84'/0'/0']${segwit}/0/*)`);
        expect(() =>
            accountDescriptors("segwit", net, segwit, { fingerprint: "xyz", path: [] }),
        ).toThrow();
    });

    it("writes the key as a tpub on test networks, and refuses anything but a public key", async () => {
        const xpub = await mockKeys.xpub(accountPath("segwit", NETWORKS.testnet4));
        expect(descriptorKey(xpub, NETWORKS.mainnet)).toBe(xpub);
        for (const id of ["testnet4", "signet"] as const) {
            const key = descriptorKey(xpub, NETWORKS[id]);
            expect(key.startsWith("tpub")).toBe(true);
            // The same key and chain code: the same addresses.
            expect(accountFromXpub("segwit", NETWORKS[id], xpub).address(0, 0).address).toBe(
                "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl",
            );
        }
        expect(() => descriptorKey("tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl", NETWORKS.mainnet)).toThrow();
        // An extended private key (BIP32 test vector 1's master).
        expect(() =>
            descriptorKey(
                "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi",
                NETWORKS.mainnet,
            ),
        ).toThrow(/public key/);
    });

    it("gives BDK, on every network, the addresses the wallet derives itself", async () => {
        const bdk = await testBdk();
        for (const id of NETWORK_IDS) {
            const net = NETWORKS[id];
            for (const type of TYPES) {
                const account = accountFromXpub(type, net, await mockKeys.xpub(accountPath(type, net)));
                const d = accountDescriptors(type, net, account.xpub);
                const wallet = bdk.Wallet.create(BDK_NETWORK[id], d.external, d.internal);
                expect(wallet.network).toBe(BDK_NETWORK[id]);
                for (const index of [0, 1, 7, 25]) {
                    expect(wallet.peek_address("external", index).address.toString()).toBe(
                        account.address(0, index).address,
                    );
                    expect(wallet.peek_address("internal", index).address.toString()).toBe(
                        account.address(1, index).address,
                    );
                }
                // Watch-only: the descriptors BDK holds are the public ones.
                expect(wallet.public_descriptor("external").split("#")[0]).toBe(d.external);
            }
        }
        // The published BIP84 and BIP86 first addresses of the test mnemonic.
        const main = NETWORKS.mainnet;
        const d84 = accountDescriptors("segwit", main, await mockKeys.xpub(accountPath("segwit", main)));
        const d86 = accountDescriptors("taproot", main, await mockKeys.xpub(accountPath("taproot", main)));
        expect(
            bdk.Wallet.create("bitcoin", d84.external, d84.internal)
                .peek_address("external", 0)
                .address.toString(),
        ).toBe("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu");
        expect(
            bdk.Wallet.create("bitcoin", d86.external, d86.internal)
                .peek_address("external", 0)
                .address.toString(),
        ).toBe("bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr");
    });

    it("is refused by BDK for the wrong network", async () => {
        const bdk = await testBdk();
        const xpub = await mockKeys.xpub(accountPath("segwit", NETWORKS.testnet4));
        const d = accountDescriptors("segwit", NETWORKS.mainnet, xpub);
        expect(() => bdk.Wallet.create("testnet4", d.external, d.internal)).toThrow();
    });
});
