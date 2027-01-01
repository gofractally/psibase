import { blockNumFromId, isHash } from "./format";
import { fetchBlock } from "./queries";

export type SearchKind = "block-number" | "hash" | "text";

export const classify = (raw: string): { kind: SearchKind; term: string } => {
    const term = raw.trim();
    if (/^#?\d+$/.test(term)) {
        return { kind: "block-number", term: term.replace(/^#/, "") };
    }
    const hex = term.replace(/^0x/i, "");
    if (isHash(hex)) return { kind: "hash", term: hex.toUpperCase() };
    return { kind: "text", term };
};

export type SearchResolution =
    | { type: "navigate"; to: string }
    | { type: "not-found"; term: string; kind: SearchKind };

export const resolveSearch = async (raw: string): Promise<SearchResolution> => {
    const { kind, term } = classify(raw);

    if (kind === "block-number") {
        return { type: "navigate", to: `/blocks/${Number(term)}` };
    }

    if (kind === "hash") {
        // A block's id starts with its number
        const num = blockNumFromId(term);
        if (num !== null) {
            const block = await fetchBlock(num);
            if (block && block.id.toUpperCase() === term) {
                return { type: "navigate", to: `/blocks/${num}` };
            }
        }
        return { type: "not-found", term, kind };
    }

    return { type: "not-found", term, kind };
};
