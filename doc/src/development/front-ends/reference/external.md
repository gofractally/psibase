# External apps

An external app is any client code that is not served from a psibase service. This implies that the client code is untrusted, and therefore it cannot interact with any of the client-side psibase infrastructure, such as that which automates transaction packing, digital signing, or transaction submission. All of this must be done manually by those building external apps.

External apps are also unable to use [plugins](../../../specifications/app-architecture/plugins.md).

## What the page library gives an external app

The page library (see [JS libraries](js-libraries.md)) gives an external app the pieces of a transaction and no signer. From `/common/tapos.js`: `fetchHead` and `hashTapos` for the header. From `/common/common-lib.js`: `fetchCheckers` and `checkerOf` for the hash of the code that checks a key, `transactionBytes` for the transaction's bytes and for what a key signs, and `pushPackedSignedTransactionToBlock` to send bytes that are already signed. The app packs the arguments of its actions and signs with a key it holds itself.
