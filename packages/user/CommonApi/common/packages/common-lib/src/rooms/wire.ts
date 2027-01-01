import { bool, boundedUtf8, bytes, list, record, u64 } from "../../../../../../../../external/psio/js/src/types";

// Mirrored by packages/local/XRooms/src/wire.rs.
const join = record("Join", { room: boundedUtf8(31), key: bytes });
const signal = record("Signal", {
    peer: u64, attempt: u64, answer: bool, description: boundedUtf8(3800),
});
const member = record("Member", { id: u64, key: bytes });
const update = record("PeerUpdate", { id: u64, peers: list(member), removed: list(u64), signals: list(signal) });

export const roomCodec = {
    async open(value: { room: string; key: Uint8Array }) {
        return join.encodeChecked(value);
    },
    async signal(value: { peer: string; attempt: string; answer: boolean; description: string }) {
        return signal.encodeChecked({ ...value, peer: BigInt(value.peer), attempt: BigInt(value.attempt) });
    },
    async read(data: Uint8Array) {
        if (data.byteLength > 8192 || !update.validate(data).ok) throw Error("Invalid room update");
        return update.decode(data);
    },
};
