// The platform's private-key text format (WIF), which the password of a
// passkey without a secret is written in. It is taken from the shared
// library's source, this one module, so that nothing else of the library
// (the client of Supervisor, messaging, prompts) is built into the vault's
// files. fallback.ts takes the recovery of a passkey's public key the same
// way.
export {
    WifError,
    looksLikeWif,
    wifDecode,
    wifEncode,
} from "../../../../CommonApi/common/packages/common-lib/src/wif";

// A field a browser and a password manager leave alone (secret-key.ts): the same way, that one module.
export { quietField } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
