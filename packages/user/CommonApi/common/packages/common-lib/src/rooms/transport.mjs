import { publicRoom, serviceStream } from "./public.mjs"
import { roomCodec } from "./wire.ts"

export function connectRoom(options, origin, ice) {
    return publicRoom({
        ...options,
        codec: roomCodec,
        subscribe: (service, receive, lost) => serviceStream(service, receive, lost, origin),
        ice,
    })
}
