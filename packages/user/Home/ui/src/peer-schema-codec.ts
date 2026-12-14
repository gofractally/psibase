// The message envelope and an app's published message schema, as the dock reads them: the records of
// rust/psibase_client_plugin/src/message.rs (`MessageEnvelope`, `MessageSchema`), unpacked (pssz) by psio's JS.
// ONE DEFINITION, IN RUST: these mirror it, and the proof that they are the same is the same bytes on both sides
// (rust/psibase_client_plugin/tests/data/message-envelope.hex, written by the Rust test and read by
// ./peer-schema.test.ts). No byte is laid out by hand here.
// (A file of its own: psio is most of what this weighs; the dock loads it with ./intro-codec.ts.)
import { bool, boundedList, boundedUtf8, bytes, optional, record, u32, u64 } from "../../../../../external/psio/js/src/types";

import type { Header, Published, SchemaCodec } from "./peer-schema";

const name = boundedUtf8(32);
export const MessageEnvelope = record("MessageEnvelope", { app: name, type: name, version: u32, sealed: bool, body: bytes, id: optional(u64) });
const MessageType = record("MessageType", { name, sealed: bool, inside: name, schema: bytes });
const MessageCall = record("MessageCall", { name, request: name, reply: name });
export const MessageSchema = record("MessageSchema", { app: name, version: u32, messages: boundedList(MessageType, 256), calls: boundedList(MessageCall, 64) });

export const schemaCodec: SchemaCodec = {
    // (The body is given back by psio as the bytes it is and dropped here: nothing of it is looked at.)
    header: (data: Uint8Array): Header | null => {
        if (!MessageEnvelope.validate(data).ok) return null;
        const { app, type, version, sealed, id } = MessageEnvelope.decode(data);
        return { app, type, version, sealed, ...(id === null || id === undefined ? {} : { id }) };
    },
    published: (data: Uint8Array): Published | null => {
        if (!MessageSchema.validate(data).ok) return null;
        const { app, version, messages, calls } = MessageSchema.decode(data);
        return { app, version, messages: messages.map((m) => ({ name: m.name, sealed: m.sealed, inside: m.inside })), calls: calls.map((c) => ({ name: c.name, request: c.request, reply: c.reply })) };
    },
};
