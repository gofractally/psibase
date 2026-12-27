// THE WALK'S OWN READER OF THE PROOF THAT A BLOCK HOLDS A TRANSACTION (gofractally/psibase#3278), for signed-log.mjs
// beside it. A node gives the sender that proof with its answer to a push (packages/system/Transact/PUSH-LEVELS.md,
// "The proof"); the supervisor checks it and keeps it with the row (src/host/inclusion-proof.ts, signed-rows.ts).
// THAT CHECK IS WHAT THE WALK TESTS, so this reader is not it and takes nothing from src/: Node's own SHA-256, and the
// rule as the "about" line of doc/consensus/vectors/inclusion-proof.json states it. proof-reader.test.mjs holds it to
// every case of that file (`node --test proof-reader.test.mjs`; no browser and no node are needed for that).
//
// WHAT IT READS: the proof AS A NODE'S JSON WRITES IT (`blockOf`): `place` and `leaves` are numbers, `subjective` a
// list of hex strings, `siblings`, `proofHash` and `header` hex strings, in either letter case (a node writes
// capitals, the vector file small letters). And, only so that it can be held to the file's refused cases, which are
// given packed: the packed record, read strictly (`membersOf`).
//
// THE RULE:
//   leaf      SHA-256(00, the transaction's id, SHA-256(list)), where list is the number of items of `subjective` in
//             four bytes, low byte first, then each item as its length, the same way, and its bytes;
//   node      the first 16 bytes of SHA-256(01, the header's `previous`, le32(level), le32(index), left, right).
//             `place` and `leaves` say which nodes lie over the leaf, on which side the reader's own value is at each,
//             and how long the other side is: 32 bytes where it is a lone leaf, 16 where it is a node. The tree over
//             the leaves [a, b) is split at a + k, k the largest power of two smaller than b - a; the node over the
//             two halves has level log2(k) + 1 and index a / 2^level;
//   trxHash   SHA-256(root, proofHash) is the header's `trxHash` (the root is the last node, or the leaf itself where
//             the block has one transaction);
//   block id  SHA-256(header) with the block's number, high byte first, over its first four bytes.
//
// WHAT IT IS: THE FOLD, HELD TO THE BLOCK ID THE NODE NAMES. From the transaction's id and the proof's members it
// comes to the id of a block; whether that is the id the node named is the caller's comparison.
//
// WHAT IT DOES NOT DO, and the supervisor's check does (its unit tests hold that): it does not unpack the header.
// `previous`, `blockNum` and `trxHash` are read WHERE THEY LIE in the header's fixed part, which is before every
// optional member, so it neither refuses a header that is not exactly its own packing nor one that has `authCode`.
// WHERE THE ID THAT IS NAMED IS THE ID OF SUCH A HEADER'S OWN BYTES, THIS READER TAKES THE PROOF (the vector file's
// last refused case is one: a claim of the header's consensus record in the longer form, every hash holding;
// proof-reader.test.mjs names it). WHETHER THE HEADER IS EXACTLY A HEADER'S PACKING is the supervisor's check
// (src/host/inclusion-proof.ts refuses at `header`), and WHETHER THE ID IS A BLOCK OF THE CHAIN is the chain's:
// neither is said here.
//
// WHOM A PROOF IS FOR: the sender of the transaction, as their own assurance that the block of that id holds it. This
// reader is a test's second opinion of the same thing, and nothing more.
import { createHash } from "node:crypto";

const HEX = /^(?:[0-9a-fA-F]{2})*$/;
/** The bytes of a hex string, in either letter case; undefined: it is not one (an odd length, another character, not a string). */
export const bytesOf = (hexed) => (typeof hexed === "string" && HEX.test(hexed) ? Buffer.from(hexed, "hex") : undefined);

const sha256 = (...parts) => createHash("sha256").update(Buffer.concat(parts)).digest();
const le32 = (value) => {
    const out = Buffer.alloc(4);
    out.writeUInt32LE(value);
    return out;
};
const whole32 = (value) => Number.isInteger(value) && value >= 0 && value <= 0xffff_ffff;

/** A leaf of the block's tree is a whole SHA-256; a node is the first 16 bytes of one. */
const LEAF_BYTES = 32;
const NODE_BYTES = 16;
/** A header's fixed part with none of its optional members: previous, blockNum, time, producer, term, commitNum, consensusState, trxHash, eventMerkleRoot. */
const HEADER_FIXED = 152;

/**
 * The nodes over leaf `place` of a tree of `leaves` leaves, FROM THE LEAF UP: each with its level and index, the side
 * the reader's own value is on, and how many bytes the other side is. (`place` < `leaves`: the caller has seen to it.)
 */
const nodesOver = (place, leaves) => {
    const up = [];
    let a = 0;
    let b = leaves;
    while (b - a > 1) {
        // k: the largest power of two smaller than b - a
        let k = 1;
        let log = 0;
        while (k * 2 < b - a) {
            k *= 2;
            log += 1;
        }
        const level = log + 1;
        const index = Math.floor(a / 2 ** level);
        if (place < a + k) {
            // (the other side is what lies right of the split: a lone leaf where that is one leaf)
            up.unshift({ level, index, side: "left", bytes: b - (a + k) === 1 ? LEAF_BYTES : NODE_BYTES });
            b = a + k;
        } else {
            up.unshift({ level, index, side: "right", bytes: k === 1 ? LEAF_BYTES : NODE_BYTES });
            a += k;
        }
    }
    return up;
};

/**
 * THE BLOCK A PROOF IS OF. `proof`: the members as a node's JSON writes them. `transactionId`: 64 hex digits, the
 * SHA-256 of the packed transaction that was signed.
 *
 * It folds: `{ blockId, blockNum, .. }`, the block's id (64 small hex digits) and number, with every value on the way
 * under the name the vector file gives it (hex, small letters). It does not: `{ refused, why }`, the step ("members":
 * the JSON is not a proof's; "header"; "place"; "path"; "trxHash") and why in a sentence. Never throws.
 * WHETHER THAT BLOCK IS THE ONE THE NODE NAMED is the caller's comparison.
 */
export const blockOf = (proof, transactionId) => {
    const no = (refused, why) => ({ refused, why });
    try {
        const id = bytesOf(transactionId);
        if (!id || id.length !== 32) return no("members", "the transaction's id is not 64 hex digits");
        if (!proof || typeof proof !== "object") return no("members", "the proof is not a record");
        const { place, leaves } = proof;
        if (!whole32(place) || !whole32(leaves)) return no("members", "`place` and `leaves` are not both numbers of 32 bits");
        const subjective = Array.isArray(proof.subjective) ? proof.subjective.map(bytesOf) : undefined;
        if (!subjective || subjective.includes(undefined)) return no("members", "`subjective` is not a list of hex strings");
        const siblings = bytesOf(proof.siblings);
        const proofHash = bytesOf(proof.proofHash);
        const header = bytesOf(proof.header);
        if (!siblings || !header) return no("members", "`siblings` and `header` are not both hex strings");
        if (!proofHash || proofHash.length !== 32) return no("members", "`proofHash` is not 64 hex digits");

        if (header.length < 4 + HEADER_FIXED || header.readUInt32LE(0) < HEADER_FIXED) return no("header", `the header is ${header.length} bytes: too few for a block's header`);
        const previous = header.subarray(4, 36);
        const blockNum = header.readUInt32LE(36);
        const trxHash = header.subarray(92, 124);

        if (place >= leaves) return no("place", `there is no place ${place} among ${leaves} leaves`);
        const over = nodesOver(place, leaves);
        const pathBytes = over.reduce((sum, node) => sum + node.bytes, 0);
        if (siblings.length !== pathBytes) return no("path", `the path of place ${place} among ${leaves} leaves is ${pathBytes} bytes; the proof has ${siblings.length}`);

        const subjectiveList = Buffer.concat([le32(subjective.length), ...subjective.flatMap((item) => [le32(item.length), item])]);
        const subjectiveHash = sha256(subjectiveList);
        const leaf = sha256(Buffer.of(0x00), id, subjectiveHash);
        const steps = [];
        let top = leaf;
        let taken = 0;
        for (const node of over) {
            const other = siblings.subarray(taken, taken + node.bytes);
            taken += node.bytes;
            const [left, right] = node.side === "left" ? [top, other] : [other, top];
            top = sha256(Buffer.of(0x01), previous, le32(node.level), le32(node.index), left, right).subarray(0, NODE_BYTES);
            steps.push({ level: node.level, index: node.index, side: node.side, other: other.toString("hex"), value: top.toString("hex") });
        }
        const trxPreimage = Buffer.concat([top, proofHash]);
        if (!sha256(trxPreimage).equals(trxHash)) return no("trxHash", "what the transaction and the path fold to is not under the header's trxHash");

        const blockId = sha256(header);
        blockId.writeUInt32BE(blockNum, 0);
        return {
            blockId: blockId.toString("hex"),
            blockNum,
            headerPrevious: previous.toString("hex"),
            headerBlockNum: blockNum,
            headerTrxHash: trxHash.toString("hex"),
            subjectiveList: subjectiveList.toString("hex"),
            subjectiveHash: subjectiveHash.toString("hex"),
            leaf: leaf.toString("hex"),
            steps,
            root: top.toString("hex"),
            trxPreimage: trxPreimage.toString("hex"),
        };
    } catch (e) {
        return no("members", `the proof could not be read: ${String(e?.message ?? e).slice(0, 200)}`);
    }
};

/** The fixed part of the packed record: place, leaves, where `subjective` and `siblings` begin, proofHash, where `header` begins. */
const RECORD_FIXED = 52;

/**
 * How many bytes the record of these members is, packed: the fixed part, the list (four bytes an item, then the
 * items; nothing where there is no item), the path, the header. undefined: the members are not a proof's.
 */
export const packedLength = (proof) => {
    const subjective = Array.isArray(proof?.subjective) ? proof.subjective.map(bytesOf) : undefined;
    const siblings = bytesOf(proof?.siblings);
    const header = bytesOf(proof?.header);
    if (!subjective || subjective.includes(undefined) || !siblings || !header) return undefined;
    return RECORD_FIXED + subjective.reduce((sum, item) => sum + 4 + item.length, 0) + siblings.length + header.length;
};

/**
 * THE MEMBERS OF A PACKED PROOF (hex in, hex in small letters out), as a node's JSON would name them; undefined: the
 * bytes are not EXACTLY the packing of one. The record has no length before it; its fixed part is 52 bytes; a member
 * of no fixed size is, in the fixed part, where it begins (from the record's start), and it ends where the next
 * begins: `subjective` right after the fixed part, then `siblings`, then `header`, which runs to the end. The list is
 * where each item begins (from the list's start), four bytes each, then the items one after the other.
 * The walk reads a node's JSON and has no use for this: the vector file gives its refused cases packed.
 */
export const membersOf = (packedHex) => {
    const packed = bytesOf(packedHex);
    if (!packed || packed.length < RECORD_FIXED) return undefined;
    const u32 = (at) => packed.readUInt32LE(at);
    const [place, leaves, atSubjective, atSiblings, atHeader] = [u32(0), u32(4), u32(8), u32(12), u32(48)];
    if (atSubjective !== RECORD_FIXED || atSiblings < atSubjective || atHeader < atSiblings || atHeader > packed.length) return undefined;
    const list = packed.subarray(atSubjective, atSiblings);
    const subjective = [];
    if (list.length > 0) {
        if (list.length < 4) return undefined;
        const first = list.readUInt32LE(0);
        if (first === 0 || first % 4 !== 0 || first > list.length) return undefined;
        const starts = Array.from({ length: first / 4 }, (_, i) => list.readUInt32LE(4 * i));
        for (let i = 0; i < starts.length; ++i) {
            const end = i + 1 < starts.length ? starts[i + 1] : list.length;
            if (end < starts[i] || end > list.length) return undefined;
            subjective.push(list.subarray(starts[i], end).toString("hex"));
        }
    }
    return {
        place,
        leaves,
        subjective,
        siblings: packed.subarray(atSiblings, atHeader).toString("hex"),
        proofHash: packed.subarray(16, 48).toString("hex"),
        header: packed.subarray(atHeader).toString("hex"),
    };
};

/**
 * ONE BIT OF A PROOF, CHANGED, for the walk's step that hands the browser a proof that must not check: the lowest bit
 * of the first byte of the path (`siblings`), or of `proofHash` where the block has one transaction and so no path.
 * Either way the fold no longer comes to the header's `trxHash`.
 * `was` and `now` are the member's hex AS IT WAS WRITTEN and as it is written with that bit changed: the same length
 * and the same letter case, so that one is put for the other in the text of a node's answer. `says` names the byte.
 * undefined: the proof has no such member.
 */
export const changedMember = (proof) => {
    const member = typeof proof?.siblings === "string" && proof.siblings.length >= 2 ? "siblings" : "proofHash";
    const was = proof?.[member];
    if (!bytesOf(was) || was.length < 2) return undefined;
    // (The lowest bit of a byte is in its second hex digit; a digit and the one that differs from it in that bit are both numerals or both letters.)
    const digit = was[1];
    const other = (parseInt(digit, 16) ^ 1).toString(16);
    const now = was[0] + (digit === digit.toLowerCase() ? other : other.toUpperCase()) + was.slice(2);
    const where = member === "siblings" ? `the path (\`siblings\`, ${was.length / 2} bytes)` : "`proofHash` (the block has one transaction, and so no path)";
    return { member, was, now, says: `the lowest bit of byte 0 of ${where}: ${was.slice(0, 2)} -> ${now.slice(0, 2)}` };
};

/**
 * WHAT OF A PROOF IS LOOKED FOR in what a page is given (the walk's step "never the proof"): each member of 16 bytes
 * and more, by name, as small hex: the header, `proofHash`, the path, each item of `subjective`. A shorter one is not
 * looked for by itself: a few bytes are found in anything.
 */
export const soughtOf = (proof) => {
    const sought = [];
    const add = (name, hexed) => {
        const bytes = bytesOf(hexed);
        if (bytes && bytes.length >= 16) sought.push([name, bytes.toString("hex")]);
    };
    add("the header", proof?.header);
    add("proofHash", proof?.proofHash);
    add("the path (siblings)", proof?.siblings);
    if (Array.isArray(proof?.subjective)) proof.subjective.forEach((item, i) => add(`subjective[${i}]`, item));
    return sought;
};

/**
 * EVERY MEMBER OF `value`, AT EVERY DEPTH, LOOKED THROUGH FOR A PROOF. `sought`: byte strings by name, as small hex
 * (`soughtOf`). Each is looked for inside a text (as hex in either letter case, and as characters that are bytes),
 * inside bytes (a buffer, or a view of one), inside a list of numbers, and in the names of members. And a byte string
 * in any of those forms that is AS LONG AS THE PACKED PROOF (`size` bytes) is found too, unless it is `own`: the
 * transaction's own bytes, as small hex, which a row is rightly given. What it cannot look into (a Blob) is said as
 * found. Gives how many members it looked at, and one line for each thing found: where, and what.
 *
 * THE WALK RUNS THIS IN A PAGE, on what the page was given, BY ITS TEXT: it uses nothing outside itself (no import,
 * no `Buffer`, nothing of this file), and must stay so.
 */
export const lookFor = (value, sought, size, own) => {
    const out = { members: 0, found: [] };
    const hexed = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    /** `had`: a byte string as small hex; `form`: what it was in the value; `whole`: it is all of a byte string, so its length counts. */
    const held = (where, had, form, whole) => {
        for (const [name, bytes] of sought) if (had.includes(bytes)) out.found.push(`${where} holds ${name} (${form})`);
        if (whole && size > 0 && had.length === size * 2 && had !== own) out.found.push(`${where} is ${form} as long as the packed proof (${size} bytes)`);
    };
    const text = (where, v) => {
        const small = v.toLowerCase();
        held(where, small, "hex in a text", /^(?:[0-9a-f]{2})+$/.test(small));
        const codes = Array.from(v, (c) => c.charCodeAt(0));
        // (Its length counts only where it is not plain text: a line of words as long as a proof is no proof.)
        if (codes.length >= 16 && codes.every((code) => code < 256)) held(where, hexed(codes), "characters that are bytes", codes.some((code) => code < 32 || code > 126));
    };
    const seen = new Set();
    const look = (v, where) => {
        out.members += 1;
        if (typeof v === "string") return text(where, v);
        if (v === null || typeof v !== "object" || seen.has(v)) return;
        seen.add(v);
        if (v instanceof ArrayBuffer) return held(where, hexed(new Uint8Array(v)), "bytes", true);
        if (ArrayBuffer.isView(v)) return held(where, hexed(new Uint8Array(v.buffer, v.byteOffset, v.byteLength)), "bytes", true);
        if (typeof Blob === "function" && v instanceof Blob) return void out.found.push(`${where} is a Blob of ${v.size} bytes, which this search cannot look into`);
        if (Array.isArray(v)) {
            if (v.length >= 16 && v.every((n) => Number.isInteger(n) && n >= 0 && n < 256)) return held(where, hexed(v), "a list of numbers", true);
            return v.forEach((each, i) => look(each, `${where}[${i}]`));
        }
        if (v instanceof Map || v instanceof Set) {
            let i = 0;
            for (const each of v instanceof Map ? v.entries() : v.values()) look(each, `${where}<${i++}>`);
            return;
        }
        for (const key of Reflect.ownKeys(v)) {
            if (typeof key === "string") text(`${where}.<name>`, key);
            look(v[key], `${where}.${String(key).slice(0, 40)}`);
        }
    };
    look(value, "answer");
    return out;
};

/**
 * AN ANSWER WITH A PROOF PUT IN IT, in every form `lookFor` looks for, and where each is (`wheres`): what the search
 * is seen to find, in the page, before it is believed where it finds nothing. `sought`, `size`: as for `lookFor`
 * (the first of `sought` is what is put). Run by its text in a page, as `lookFor` is: nothing outside itself.
 */
export const planted = (sought, size) => {
    const bytes = (hexed) => Uint8Array.from(hexed.match(/../g), (pair) => parseInt(pair, 16));
    const first = sought[0][1];
    const answer = {
        rows: [
            { words: `00${first.toUpperCase()}ff` },
            { deep: { deeper: [bytes(`00${first}ff`)] } },
            { listed: Array.from(bytes(first)) },
            { characters: String.fromCharCode(...bytes(first)) },
            { whole: new Uint8Array(size) },
            { [first]: 1 },
            { buffer: bytes(first).buffer },
        ],
        more: false,
    };
    return { answer, wheres: ["answer.rows[0].words", "answer.rows[1].deep.deeper[0]", "answer.rows[2].listed", "answer.rows[3].characters", "answer.rows[4].whole", "answer.rows[5].<name>", "answer.rows[6].buffer"] };
};
