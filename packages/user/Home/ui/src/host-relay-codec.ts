// The record a host answers `GET /v1/ice` with, as the dock reads it: `Ice` of packages/local/XFiles/wire/src/lib.rs,
// unpacked (pssz) by psio's JS. ONE DEFINITION, IN RUST: this mirrors it field for field, in its order and with its
// types (unbounded text and lists, as the Rust record has them: a bound would change the packed form; what the dock
// takes of it is bounded AFTER it is read, ./host-relay.ts `serversOf`). No byte is laid out by hand here.
// NOT YET HELD TO BYTES THE RUST SIDE WROTE: the tree has no packed `Ice` written by the service to read here, and
// the tests pack with this same definition. One belongs with the dock's call to a host, when that is built.
// (A file of its own: psio is most of what this weighs; the dock loads it when a host first answers, not to draw.)
import { list, record, u64, utf8 } from "../../../../../external/psio/js/src/types";

export const Ice = record("Ice", { urls: list(utf8), username: utf8, credential: utf8, expires_ms: u64, refresh_ms: u64 });

/** The record as psio read it (its two times as bigints); null: these bytes are not one. */
export const iceOf = (body: Uint8Array) => (Ice.validate(body).ok ? Ice.decode(body) : null);
