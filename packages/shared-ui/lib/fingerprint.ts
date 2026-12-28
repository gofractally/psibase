// A FINGERPRINT AS A PERSON READS ONE: the hex digits of a hash, or of its beginning, IN FOURS. It is the pages' one
// form for what names code or a key by its hash: read aloud and compared four digits at a time, never shown as one
// unbroken run of hex. The words of a beginning are the first words of the whole: the beginning a page shows of the
// hash of a checker's code (gofractally/psibase#3275) reads as the first words of that hash. A beginning is for
// reading only: what names the code is the whole hash.
//
// This module imports nothing and touches no `window`: a page takes the file by its path, and a page that is served
// as plain files takes it from the chain's copy of the common library, which hands on this same function.

/** `hex` in fours, one space between them and none at either end: "93a44bbb96c7" is "93a4 4bbb 96c7". */
export const fingerprintWords = (hex: string): string => hex.replace(/(.{4})(?=.)/g, "$1 ");
