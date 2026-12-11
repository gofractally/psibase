# Signing: terms of service

Draft. These terms have not been reviewed by a lawyer or approved by the
owner of this network; they say plainly what the software does and does not
do.

1. **The service keeps no private key.** Each provider keeps its own secret
   on its own machine. The chain holds public keys, requests and
   signatures.
2. **A provider signs what the owning app asks.** A request that is final on
   the chain and comes from the key's owner is signed as it is. The provider
   does not judge the app's rules; a fault in the owning app can ask for a
   signature nobody wanted.
3. **A signature cannot be taken back** once it has been published.
4. **Providers are named by the service's account**, when it is set up. Who
   they are, and whether they are independent of each other, is for the
   network and for each app that relies on them to say.
5. **No warranty.** The software is provided as it is, without warranty of
   any kind. It has not been audited.
