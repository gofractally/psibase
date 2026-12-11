# A network's profile document

What a network says of itself to people and to other networks
(gofractally/psibase#2448). A PUBLIC FORMAT: other networks' pages and
tools read it.

## What it is

- ONE DOCUMENT for a network, in **pjson** (psio's binary JSON), at most
  **16 KiB** (16,384 bytes).
- It is stored in the network's content store (`ipfs`) and named by its
  **content id**: the id the IPFS tools give the same bytes under the
  profile `unixfs-v1-2025`. A document this small is one chunk, so its id
  is that of a raw leaf: CIDv1, codec `raw`, sha2-256. As bytes it is 36:
  `01 55 12 20` and the SHA-256 of the document. As text it is `bafkrei…`
  (59 characters).
- The chain holds ONLY THE ID, in the `branding` service's row. The
  account `branding` changes it (`setProfile(document)`, or
  `setProfileJson(text)` for JSON text, which is turned into pjson on
  chain; `removeProfile()`).
- Every change is emitted with the network's name as the name event:
  `NameEvent { serial, time, name, profile }` (emitter `branding`, key
  `name`). So which document is the network's is proven from a block by a
  light client, as the name is, and relay on another chain keeps the id
  for the channel.
- ANYBODY MAY SERVE THE BYTES and nobody can forge them: whoever fetches
  the document hashes it and compares with the id proven. Where it is
  fetched from does not matter.

## Reading it

1. Take the profile id proven for the network (relay's channel row,
   `profile`; or the network's own `branding` query `networkProfile`).
2. Get the bytes from any store that has them. On a psibase network:
   `GET https://ipfs.<network>/ipfs/<id in text>`.
3. Require: at most 16,384 bytes, and `01 55 12 20` + SHA-256(bytes) equal
   to the id. Otherwise it is not the document.
4. Read it as pjson. Members that are not known are ignored.

## The members pages read

All are optional. A page shows what is there and nothing for what is not.

| Member | Type | What it is |
|---|---|---|
| `name` | text | The network's name as it is displayed: any case, spaces allowed. (The PROVEN name of a network is the account-form name of the name event, which is what services use; this one is for people.) |
| `description` | text | One line about the network. A page may cut it at 80 characters |
| `icon` | text | The content id (text form) of the network's icon: a PNG, JPEG or WebP image of at most 32 KiB, one chunk, so again a raw leaf verified by one hash. The image is NOT in the document. Fetched and checked the same way as the document |
| `about` | text | More about the network: plain text, several lines |
| `links` | list of `{ "label": text, "url": text }` | Where to read more. A page shows only `https` addresses |

Reserved for later, with no meaning yet: `providers`.

A document may hold anything else. It is kept as it is, passed on as it
is, and ignored by a page that does not know it.

## What it is not

- Not a place for anything a service must act on: services read the name
  event's `name`, which is on chain. The document is fetched, and a chain
  never fetches.
- Not checked by `branding` beyond "it is pjson and at most 16 KiB". What
  the members say is the network's own word.

## Who may change it

The account `branding`. On a network with more than one producer its
actions, like those of the other accounts that speak for the whole
network, are proposed to need the agreement of more than two thirds of the
producers. Proposed only: nothing is built for that here.
