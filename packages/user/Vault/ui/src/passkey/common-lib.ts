// The platform's private-key text format (WIF), which an account's signing
// key is shown in, and which a secret key (a network's seed) is written and
// read in (secret-key.ts). It is taken from the shared library's source,
// this one module, so that nothing else of the library (the client of
// Supervisor, messaging, prompts) is built into the vault's files.
export {
    WifError,
    wifDecode,
    wifEncode,
} from "../../../../CommonApi/common/packages/common-lib/src/wif";

// A field a browser and a password manager leave alone (secret-key.ts): the same way, that one module.
export { quietField } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";
