// THE HEAD A SIGNER READS (doc/consensus/claims.md, section 8): what a node
// answers `GET /common/tapos/head`, one packed record
// (`psibase::SigningHead`), read after the person said yes, once for one
// signing: the block to name, the head's time, and the pair the budget is
// counted in, all of ONE state. Not consensus.
//
// THE ONE READER OF A HEAD. A signing head is read with the format
// library's CHECKED reader (psio's `validate`, then `decode`), and what
// bytes are a head is that reader's verdict alone: nothing here measures
// the bytes or takes a member by its place. The rule is the record's on
// every side: a reader that trusts its bytes is no reader of a head. After
// the format's verdict come two checks that are about the chain and not
// the format, each with words of its own.
//
// THE ONLY MODULE OF THIS LIBRARY THAT IMPORTS THE FORMAT LIBRARY, by its
// path in the tree, as the Supervisor's host does. It is reached through
// tapos.ts alone, the entry `./tapos` (dist/tapos.js): the library's main
// entry does not reach it. A page's build and vitest load it. Plain `node`
// does not load that library's TypeScript: a script run by plain node
// reads a head through the built entry, and whoever must stay loadable by
// plain node takes this module's type alone (`import type`).
//
// ITS TESTS run under vitest, in the Supervisor page's suite:
// packages/user/Supervisor/ui/src/common-lib-signing-head.test.ts.
import { bool, fixedBytes, i64, record, u8, u32, u64 } from "../../../../../../../external/psio/js/src/index";
import { namedBlock } from "./transaction-bytes";

/** What a node answers a signer: the members of the packed record, in its order. */
export type SigningHead = {
    headNum: number;
    /** The head's time in whole seconds since 1970: an expiration or a sequence is counted from this. */
    headTime: bigint;
    /** The block to name: the newest final block while the chain's record still holds it, otherwise the head. */
    refBlockIndex: number;
    refBlockNum: number;
    /** Its WHOLE id: what goes into `signedHash` (transaction-bytes.ts `whatAKeySigns`). */
    refBlockId: Uint8Array;
    /** Whether the named block is final. A signature for a block that is not final is no signature on a fork without it. */
    isFinal: boolean;
    /** The pair in force for a transaction that names that block; a sign-in reads the head for these alone. */
    claimGasLimit: bigint;
    claimGasSetup: bigint;
};

/**
 * The record as the format library declares one: the members of
 * `psibase::SigningHead` (libraries/psibase/common/include/psibase/claims.hpp)
 * in its order. THE ONE DECLARATION on the browser side. Made at the first
 * reading and kept: a page that reads no head declares nothing.
 */
const declare = () =>
    record("SigningHead", {
        headNum: u32,
        headTime: i64,
        refBlockIndex: u8,
        refBlockNum: u32,
        refBlockId: fixedBytes(32),
        isFinal: bool,
        claimGasLimit: u64,
        claimGasSetup: u64,
    });
let declared: ReturnType<typeof declare> | undefined;

/**
 * The head from its packed bytes, as the format's checked reader reads the
 * record. Throws "not a packed signing head" on bytes that reader refuses;
 * and, in words of its own, on a head that contradicts itself: an index
 * that does not name its block under its own head (`namedBlock`), or an id
 * that does not begin with its block's number (most significant byte
 * first, as every block's id does).
 */
export const readSigningHead = (packed: Uint8Array): SigningHead => {
    const Head = (declared ??= declare());
    if (!Head.validate(packed).ok) throw new Error("not a packed signing head");
    const head: SigningHead = Head.decode(packed);
    if (namedBlock(head.headNum, head.refBlockIndex) !== head.refBlockNum) throw new Error("a signing head whose index does not name its block");
    const [first, second, third, fourth] = head.refBlockId;
    if (((first << 24) | (second << 16) | (third << 8) | fourth) >>> 0 !== head.refBlockNum) throw new Error("a signing head whose block's id does not begin with its number");
    return head;
};
