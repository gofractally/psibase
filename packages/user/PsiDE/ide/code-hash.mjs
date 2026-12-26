import { createHash } from "node:crypto";

// Exact counterpart of psibase::app_deploy::deployed_code_hash. ipfs.deploy
// frames the plain file in uncompressed Brotli meta-blocks. Feed the framing
// straight into SHA-256 without allocating another copy of the whole module.
// File CIDs and build receipts continue to hash the original bytes.
export function deployedCodeHash(wasm) {
  const digest = createHash("sha256");
  const block = 1 << 16;
  const header = Buffer.alloc(3);
  for (let offset = 0; offset < wasm.length; offset += block) {
    const piece = wasm.subarray(offset, offset + block);
    // The first block includes the stream's initial window bit.
    const bits = ((piece.length - 1) | (1 << 16)) << (offset ? 3 : 4);
    header.writeUIntLE(bits, 0, 3);
    digest.update(header).update(piece);
  }
  return digest.update(Uint8Array.of(wasm.length ? 3 : 6)).digest("hex");
}
