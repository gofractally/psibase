import { describe, expect, it } from "vitest";

import {
    AddressError,
    buildBip21,
    isBip21,
    parseBip21,
    parseRecipient,
} from "./address";
import { NETWORKS } from "./networks";

const main = NETWORKS.mainnet;
const test4 = NETWORKS.testnet4;
const signet = NETWORKS.signet;

const MAIN = {
    p2wpkh: "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu",
    p2tr: "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
    p2wsh: "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
    p2pkh: "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2",
    p2sh: "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy",
};
const TEST = {
    p2wpkh: "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl",
    p2pkh: "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn",
    p2sh: "2MzQwSSnBHWHqSAqtTVQ6v47XtaisrJa1Vc",
};

describe("recipient addresses", () => {
    it("accepts every supported type on its own network", () => {
        for (const [kind, address] of Object.entries(MAIN)) {
            const r = parseRecipient(address, main);
            expect(r.kind).toBe(kind);
            expect(r.address).toBe(address);
        }
        for (const [kind, address] of Object.entries(TEST)) {
            expect(parseRecipient(address, test4).kind).toBe(kind);
            expect(parseRecipient(address, signet).kind).toBe(kind);
        }
        expect(parseRecipient(MAIN.p2wpkh, main).script.length).toBe(22);
        expect(parseRecipient(MAIN.p2tr, main).script.length).toBe(34);
        expect(parseRecipient(MAIN.p2pkh, main).script.length).toBe(25);
        expect(parseRecipient(MAIN.p2sh, main).script.length).toBe(23);
    });

    it("tolerates surrounding space and upper-case bech32", () => {
        expect(parseRecipient(`  ${MAIN.p2wpkh}\n`, main).address).toBe(
            MAIN.p2wpkh,
        );
        expect(parseRecipient(MAIN.p2wpkh.toUpperCase(), main).address).toBe(
            MAIN.p2wpkh,
        );
    });

    it("names the other network instead of calling the address invalid", () => {
        const code = (address: string, network: typeof main) => {
            try {
                parseRecipient(address, network);
            } catch (e) {
                return e instanceof AddressError ? e.code : "other";
            }
            return "accepted";
        };
        for (const address of Object.values(MAIN)) {
            expect(code(address, test4)).toBe("wrong-network");
            expect(code(address, signet)).toBe("wrong-network");
        }
        for (const address of Object.values(TEST))
            expect(code(address, main)).toBe("wrong-network");
        expect(() => parseRecipient(TEST.p2wpkh, main)).toThrow(/test network/);
        expect(() => parseRecipient(MAIN.p2tr, test4)).toThrow(/mainnet address/);
    });

    it("refuses damaged and foreign strings", () => {
        const bad = [
            "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyv", // checksum
            "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN3", // checksum
            "bc1Qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu", // mixed case
            "0x52908400098527886E0F7030069857D2E4169EE7",
            "hello",
        ];
        for (const address of bad)
            expect(() => parseRecipient(address, main), address).toThrow(
                /not a valid/,
            );
        expect(() => parseRecipient("   ", main)).toThrow(/Enter an address/);
    });

    it("takes a Regtest address on Regtest, and refuses it on mainnet as a test network's", () => {
        const regtest = "bcrt1qs758ursh4q9z627kt3pp5yysm78ddny6txaqgw";
        expect(parseRecipient(regtest, NETWORKS.regtest).kind).toBe("p2wpkh");
        expect(() => parseRecipient(regtest, main)).toThrow(/test network address/);
        // Testnet's own bech32 prefix is not Regtest's.
        expect(() => parseRecipient(TEST.p2wpkh, NETWORKS.regtest)).toThrow(/not a valid/);
    });
});

describe("BIP21", () => {
    it("parses a payment link", () => {
        expect(isBip21("BITCOIN:abc")).toBe(true);
        expect(isBip21(MAIN.p2wpkh)).toBe(false);
        expect(
            parseBip21(
                `bitcoin:${MAIN.p2wpkh}?amount=0.0015&label=Coffee%20shop&message=Order+7`,
            ),
        ).toEqual({
            address: MAIN.p2wpkh,
            amount: 150_000n,
            label: "Coffee shop",
            message: "Order 7",
        });
        expect(parseBip21(`bitcoin:${MAIN.p2tr}`)).toEqual({ address: MAIN.p2tr });
        expect(parseBip21(`bitcoin:${MAIN.p2tr}?somethingnew=1`).address).toBe(
            MAIN.p2tr,
        );
    });

    it("refuses required parameters it does not know, and bad amounts", () => {
        expect(() => parseBip21(`bitcoin:${MAIN.p2tr}?req-x=1`)).toThrow(
            /does not support/,
        );
        expect(() => parseBip21(`bitcoin:${MAIN.p2tr}?amount=1e3`)).toThrow(
            /amount/,
        );
        expect(() => parseBip21("litecoin:abc")).toThrow(AddressError);
    });

    it("builds a link that parses back", () => {
        const uri = buildBip21({
            address: MAIN.p2wpkh,
            amount: 123_456_789n,
            label: "Rent & bills",
        });
        expect(uri).toBe(
            `bitcoin:${MAIN.p2wpkh}?amount=1.23456789&label=Rent%20%26%20bills`,
        );
        expect(parseBip21(uri)).toEqual({
            address: MAIN.p2wpkh,
            amount: 123_456_789n,
            label: "Rent & bills",
        });
        expect(buildBip21({ address: MAIN.p2wpkh })).toBe(`bitcoin:${MAIN.p2wpkh}`);
        expect(buildBip21({ address: MAIN.p2wpkh, amount: 100_000_000n })).toBe(
            `bitcoin:${MAIN.p2wpkh}?amount=1`,
        );
    });
});
