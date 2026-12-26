// A ROUND'S PROGRAM AS THE CHAIN STORES IT.
//
// The chain stores code as one Brotli stream and knows it by the SHA-256 of that stream, not of the
// module in it (doc/consensus/claims.md, section 5). The mining service runs no compressor in a
// transaction: it puts the round's program in a stream WITHOUT compressing it, and the hash it keeps in
// the round's row and tells in the round's event is of those bytes. A miner that has made the program
// from the seed puts it in the same form before it compares.
//
// The form (the Rust library's `code_not_compressed`; the cases `notCompressed` of
// doc/consensus/vectors/stored-code.json, which this file's test reads): bits fill a byte from its least
// significant end. The stream's first bit is 0. For every 65,536 bytes of the module, and for the rest,
// one meta-block: the bit 0 (not the last), the bits 00 (its length in 16 bits), its length less one,
// the bit 1 (not compressed), zero bits to the end of the byte, then the bytes. Then the bits 1 1. So
// three bytes before each piece and the byte 03 at the end; no bytes at all are the one byte 06.

const PIECE = 1 << 16;

export function codeNotCompressed(module: Uint8Array): Uint8Array<ArrayBuffer> {
    if (module.length === 0) return Uint8Array.of(0x06);
    const code = new Uint8Array(module.length + 3 * Math.ceil(module.length / PIECE) + 1);
    let at = 0;
    for (let from = 0; from < module.length; from += PIECE) {
        const piece = module.subarray(from, from + PIECE);
        // The first meta-block comes after the stream's own first bit.
        const head = from === 0 ? ((piece.length - 1) << 4) | (1 << 20) : ((piece.length - 1) << 3) | (1 << 19);
        code[at++] = head & 0xff;
        code[at++] = (head >>> 8) & 0xff;
        code[at++] = (head >>> 16) & 0xff;
        code.set(piece, at);
        at += piece.length;
    }
    code[at] = 0x03;
    return code;
}
