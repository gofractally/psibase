// The double SHA-256 of an 80-byte header for a run of nonces, one nonce
// an invocation (gofractally/psibase#2506). The same arithmetic as the
// page's WebAssembly miner (packages/user/Mining/miner): the state after
// the header's first 64 bytes is given, and each nonce costs two
// compressions.

struct Work {
    mid: array<u32, 8>,     // the state after the first block
    tail: array<u32, 3>,    // header bytes 64..76 as big-endian words
    start: u32,             // the first nonce of this run
    target_words: array<u32, 8>,  // the target, most significant word first
    width: u32,             // invocations in a row of the grid
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

struct Found {
    count: atomic<u32>,     // how many nonces of the run met the target
    nonce: atomic<u32>,     // one of them
}

@group(0) @binding(0) var<storage, read> work: Work;
@group(0) @binding(1) var<storage, read_write> found: Found;

const K = array<u32, 64>(
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
);

const INIT = array<u32, 8>(
    0x6a09e667u, 0xbb67ae85u, 0x3c6ef372u, 0xa54ff53au, 0x510e527fu, 0x9b05688cu, 0x1f83d9abu, 0x5be0cd19u,
);

fn rotr(x: u32, n: u32) -> u32 {
    return (x >> n) | (x << (32u - n));
}

fn swap(x: u32) -> u32 {
    return (x << 24u) | ((x & 0xff00u) << 8u) | ((x >> 8u) & 0xff00u) | (x >> 24u);
}

fn compress(state: array<u32, 8>, block: array<u32, 16>) -> array<u32, 8> {
    var w: array<u32, 64>;
    for (var i = 0u; i < 16u; i++) {
        w[i] = block[i];
    }
    for (var i = 16u; i < 64u; i++) {
        let s0 = rotr(w[i - 15u], 7u) ^ rotr(w[i - 15u], 18u) ^ (w[i - 15u] >> 3u);
        let s1 = rotr(w[i - 2u], 17u) ^ rotr(w[i - 2u], 19u) ^ (w[i - 2u] >> 10u);
        w[i] = w[i - 16u] + s0 + w[i - 7u] + s1;
    }
    var a = state[0]; var b = state[1]; var c = state[2]; var d = state[3];
    var e = state[4]; var f = state[5]; var g = state[6]; var h = state[7];
    for (var i = 0u; i < 64u; i++) {
        let s1 = rotr(e, 6u) ^ rotr(e, 11u) ^ rotr(e, 25u);
        let ch = (e & f) ^ (~e & g);
        let t1 = h + s1 + ch + K[i] + w[i];
        let s0 = rotr(a, 2u) ^ rotr(a, 13u) ^ rotr(a, 22u);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    return array<u32, 8>(state[0] + a, state[1] + b, state[2] + c, state[3] + d, state[4] + e, state[5] + f, state[6] + g, state[7] + h);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let nonce = work.start + id.y * work.width + id.x;
    var second: array<u32, 16>;
    second[0] = work.tail[0];
    second[1] = work.tail[1];
    second[2] = work.tail[2];
    second[3] = swap(nonce);
    second[4] = 0x80000000u;
    second[15] = 640u;
    let first_hash = compress(work.mid, second);
    var third: array<u32, 16>;
    for (var i = 0u; i < 8u; i++) {
        third[i] = first_hash[i];
    }
    third[8] = 0x80000000u;
    third[15] = 256u;
    let hash = compress(INIT, third);
    // The hash is a number whose last byte is the most significant.
    var meets = true;
    for (var i = 0u; i < 8u; i++) {
        let word = swap(hash[7u - i]);
        if (word != work.target_words[i]) {
            meets = word < work.target_words[i];
            break;
        }
    }
    if (meets) {
        atomicAdd(&found.count, 1u);
        atomicStore(&found.nonce, nonce);
    }
}
