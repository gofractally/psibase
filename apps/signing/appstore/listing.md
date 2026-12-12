# Signing

A service other apps use, not one a person opens. An app (a bridge, for
example) asks a provider named here to make a key that the app owns. Later
the app asks for a signature of an exact 32-byte digest, and the provider's
own program signs it and publishes the signature on the chain, where anyone
can check it and use it.

## How it works

1. The service's account names the providers once, when it is set up.
2. An app calls `newKey(provider)`. The provider's program sees the request
   when it is final and publishes the key's public half. It cannot be
   replaced afterwards.
3. Only the app that owns the key can call `requestHash(key, path, hash)`.
4. The provider's program signs exactly that digest and publishes the
   signature. The service stores it only if it verifies against the key.

Signatures are secp256k1 ECDSA over the digest as given: the app builds the
digest its own protocol needs (a Bitcoin input, an Ethereum message).

## Who holds the keys

The providers do, each on its own machine, each with its own secret. The
chain never holds a private key. An app that wants no single provider able
to spend takes a key from each of several providers and requires more than
one signature under its own rules (the bridges use three providers and need
two). Whether the providers are really independent people on separate
machines is a fact about the network, not something this service can prove.

## What it does not do

It does not decide what may be signed: the app that owns a key is the
authority, and a final request from it is signed. It has no threshold keys,
no key rotation and no fees for providers. It has not been audited.
