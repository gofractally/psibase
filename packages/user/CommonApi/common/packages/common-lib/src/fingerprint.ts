// A fingerprint as a person reads one, in fours. THE FUNCTION IS NOT HERE: it is packages/shared-ui/lib/fingerprint.ts,
// handed on as it is, so that a page served as plain files (which has only the chain's copy of this library) writes
// the same form as a built page that takes the shared file by its path. Nothing is added to it here and no copy is
// kept (test/fingerprint.test.mjs).
export { fingerprintWords } from "../../../../../../shared-ui/lib/fingerprint.ts";
