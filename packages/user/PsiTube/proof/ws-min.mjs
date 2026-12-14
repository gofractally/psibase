// The least of RFC 6455 a tracker for the proof needs: the handshake, text
// messages either way, ping, close. No extension, no binary message. (Node
// 22 has no websocket server of its own, and none was fetched.)
import { createHash } from "node:crypto";

const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/** The answer to an upgrade request; null: it is not one. */
export const acceptHeaders = (request) => {
    const key = request.headers["sec-websocket-key"];
    if (request.method !== "GET" || (request.headers.upgrade ?? "").toLowerCase() !== "websocket" || typeof key !== "string") return null;
    const accept = createHash("sha1").update(key + GUID).digest("base64");
    return `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`;
};

/** One frame from a server: never masked. */
export const frame = (opcode, payload) => {
    const n = payload.length;
    const head = n < 126 ? Buffer.from([0x80 | opcode, n]) : n < 65536 ? Buffer.from([0x80 | opcode, 126, n >> 8, n & 255]) : null;
    if (head === null) throw new Error("too large for this server");
    return Buffer.concat([head, payload]);
};

/**
 * Reads a client's frames out of the bytes of a socket. `feed(bytes)`
 * answers the whole messages that ended in them: `{ text }`, `{ ping }`,
 * `{ close: true }`, or `{ fault }` (the socket is then to be closed).
 */
export const reader = (most) => {
    let held = Buffer.alloc(0);
    let parts = [];
    let partsBytes = 0;
    return (bytes) => {
        held = Buffer.concat([held, bytes]);
        const out = [];
        for (;;) {
            if (held.length < 2) return out;
            const fin = (held[0] & 0x80) !== 0;
            const opcode = held[0] & 0x0f;
            if ((held[0] & 0x70) !== 0 || (held[1] & 0x80) === 0) return [...out, { fault: "not a client's frame" }];
            let n = held[1] & 0x7f;
            let at = 2;
            if (n === 126) {
                if (held.length < 4) return out;
                n = held.readUInt16BE(2);
                at = 4;
            } else if (n === 127) return [...out, { fault: "too large" }];
            if (n + partsBytes > most) return [...out, { fault: "too large" }];
            if (held.length < at + 4 + n) return out;
            const mask = held.subarray(at, at + 4);
            const payload = Buffer.from(held.subarray(at + 4, at + 4 + n));
            for (let i = 0; i < n; i++) payload[i] ^= mask[i & 3];
            held = held.subarray(at + 4 + n);
            if (opcode === 8) return [...out, { close: true }];
            if (opcode === 9) out.push({ ping: payload });
            else if (opcode === 10) continue;
            else if (opcode === 1 || opcode === 0) {
                if ((opcode === 1) !== (parts.length === 0)) return [...out, { fault: "out of order" }];
                parts.push(payload);
                partsBytes += n;
                if (fin) {
                    out.push({ text: Buffer.concat(parts).toString("utf8") });
                    parts = [];
                    partsBytes = 0;
                }
            } else return [...out, { fault: "not text" }];
        }
    };
};
