// Reading what a person pasted into "send to": an address of the selected
// network, or a BIP21 `bitcoin:` URI carrying one.
import { Address, OutScript } from "@scure/btc-signer";

import { AmountError, parseBtc } from "./format";
import { NETWORKS, type Network } from "./networks";

export type AddressErrorCode = "empty" | "wrong-network" | "invalid";

export class AddressError extends Error {
    constructor(
        readonly code: AddressErrorCode,
        message: string,
    ) {
        super(message);
    }
}

export interface Recipient {
    /** The address in its canonical spelling. */
    address: string;
    script: Uint8Array;
    kind: "p2pkh" | "p2sh" | "p2wpkh" | "p2wsh" | "p2tr";
}

const KINDS = {
    pkh: "p2pkh",
    sh: "p2sh",
    wpkh: "p2wpkh",
    wsh: "p2wsh",
    tr: "p2tr",
} as const;

const decode = (address: string, network: Network): Recipient | null => {
    try {
        const out = Address(network.address).decode(address);
        if (!(out.type in KINDS)) return null;
        return {
            address,
            script: OutScript.encode(out),
            kind: KINDS[out.type as keyof typeof KINDS],
        };
    } catch {
        return null;
    }
};

/**
 * The recipient an address names on `network`. An address of another
 * network is refused by name: sending test coins to a mainnet address, or
 * the reverse, is the mistake this exists to stop.
 */
export const parseRecipient = (text: string, network: Network): Recipient => {
    let address = text.trim();
    if (!address) throw new AddressError("empty", "Enter an address.");
    // Bech32 is case-insensitive and QR codes carry it in capitals; base58
    // is case-sensitive and must be left alone.
    if (/^(bc|tb|bcrt)1[0-9a-z]+$/i.test(address) && address === address.toUpperCase())
        address = address.toLowerCase();

    const here = decode(address, network);
    if (here) return here;

    const elsewhere = Object.values(NETWORKS).find(
        (n) => n.isTest !== network.isTest && decode(address, n),
    );
    if (elsewhere)
        throw new AddressError(
            "wrong-network",
            elsewhere.isTest
                ? `This is a test network address. You are on ${network.name} (mainnet), so sending to it would lose real bitcoin.`
                : `This is a Bitcoin mainnet address, but you are on ${network.name}. Switch networks to pay it.`,
        );
    throw new AddressError(
        "invalid",
        "This is not a valid Bitcoin address. Check it for missing or changed characters.",
    );
};

export interface Bip21 {
    address: string;
    amount?: bigint;
    label?: string;
    message?: string;
}

export const isBip21 = (text: string) => /^bitcoin:/i.test(text.trim());

/**
 * A `bitcoin:` URI's parts. The address is not validated here (that needs a
 * network). A URI with a required parameter this wallet does not understand
 * is refused, as BIP21 says it must be.
 */
export const parseBip21 = (text: string): Bip21 => {
    const m = /^bitcoin:(?:\/\/)?([^?]*)(?:\?(.*))?$/i.exec(text.trim());
    if (!m)
        throw new AddressError("invalid", "This is not a bitcoin: payment link.");
    const out: Bip21 = { address: m[1] };
    let params: URLSearchParams;
    try {
        out.address = decodeURIComponent(m[1]);
        params = new URLSearchParams(m[2] ?? "");
    } catch {
        throw new AddressError("invalid", "This payment link is malformed.");
    }
    for (const [key, value] of params) {
        const k = key.toLowerCase();
        if (k === "amount") {
            try {
                out.amount = parseBtc(value);
            } catch (e) {
                if (e instanceof AmountError)
                    throw new AddressError(
                        "invalid",
                        "This payment link has an amount that cannot be read.",
                    );
                throw e;
            }
        } else if (k === "label") out.label = value;
        else if (k === "message") out.message = value;
        else if (k.startsWith("req-"))
            throw new AddressError(
                "invalid",
                "This payment link needs a feature this wallet does not support.",
            );
    }
    return out;
};

/** A BIP21 URI for a QR code. The amount is BTC with a decimal point. */
export const buildBip21 = (req: Bip21): string => {
    const params: string[] = [];
    if (req.amount !== undefined && req.amount > 0n) {
        const whole = req.amount / 100_000_000n;
        const frac = (req.amount % 100_000_000n)
            .toString()
            .padStart(8, "0")
            .replace(/0+$/, "");
        params.push(`amount=${whole}${frac ? `.${frac}` : ""}`);
    }
    if (req.label) params.push(`label=${encodeURIComponent(req.label)}`);
    if (req.message) params.push(`message=${encodeURIComponent(req.message)}`);
    return `bitcoin:${req.address}${params.length ? `?${params.join("&")}` : ""}`;
};
