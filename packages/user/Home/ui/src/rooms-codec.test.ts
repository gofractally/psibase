import { expect, it } from "vitest";
import { roomCodec } from "../../../CommonApi/common/packages/common-lib/src/rooms/wire";

const fromHex = (s: string) => Uint8Array.from(s.match(/../g)!, pair => parseInt(pair, 16));

it("matches XRooms PSSZ join and signal vectors with full-width identifiers", async () => {
    const key = fromHex("02" + "11".repeat(32));
    expect(await roomCodec.open({room: "trade", key})).toEqual(fromHex("08000000080000000d000000747261646502" + "11".repeat(32)));
    expect(await roomCodec.signal({
        peer: "18446744073709551614", attempt: "9007199254740993", answer: true, description: "v=0",
    })).toEqual(fromHex("1300feffffffffffffff0100000000002000011300763d30"));
    await expect(roomCodec.open({room: "x".repeat(32), key})).rejects.toThrow();
});

it("reads Rust PeerUpdate and rejects damaged or oversized input", async () => {
    const event = fromHex("14000000ffffffffffffffff14000000140000001c0000002a00000000000000040000001300feffffffffffffff0100000000002000011300763d30");
    expect(await roomCodec.read(event)).toEqual({
        id: 18446744073709551615n, peers: [], removed: [42n],
        signals: [{peer: 18446744073709551614n, attempt: 9007199254740993n, answer: true, description: "v=0"}],
    });
    await expect(roomCodec.read(new Uint8Array(8193))).rejects.toThrow();
    const damaged = event.slice();
    damaged[0] = 255;
    await expect(roomCodec.read(damaged)).rejects.toThrow();
});
