# Icons, banners and screenshots for the store

(gofractally/psibase#2485, "The look". The files of a listing: `STORE.md`.)

The store should feel like one place. That comes from every app drawing
its icon on the same grid, and from the store, not the app, cutting the
corners.

## The icon: `appstore/img/icon.svg`

- **A full square, edge to edge.** `viewBox="0 0 120 120"`, with a
  background that fills it. Do not draw rounded corners, a border or a
  shadow: the store masks every icon to the same rounded square with
  continuous corners, and adds a hairline so that a light icon holds on a
  light page and a dark one on a dark page.
- **One shape.** A single thing a person can name (a folder, a wallet, a
  bridge, a check mark), in one colour, on the background. A second,
  smaller shape only where it tells two apps apart.
- **Inside the safe area**: x and y from 24 to 96 (the middle 60%). The
  mask cuts the corners outside it. Centre the shape by eye, not by box.
- **Bold.** Strokes 6 units or thicker, round caps and joins, corners of
  shapes rounded. Nothing thinner than 4 units: at 32 pixels a unit is a
  quarter of a pixel.
- **The background**: one flat colour, or one gradient of two stops from
  top (lighter) to bottom (deeper) of the same hue. No photographs, no
  textures, no gloss.
- **No words and no letters**, unless the letter is the thing itself (a
  currency's symbol).
- **Check it at 32 pixels.** If the shape cannot be named there, simplify
  it. Check it on a light page and on a dark one.
- **Your own work, or free to use**: an outside mark only with its licence
  read at the source and written down in `appstore/CREDITS.md` (source,
  the licence as stated there, attribution).

`icons/TEMPLATE.svg` has the grid and the safe area. `icons/` holds the
network's own family: the store, the tutorial app, the wallet, Files, the
vault, profile, resources, the bridge, networks, exchange, symbols,
contacts, and the Bitcoin wallet, Bitcoin bridge and Ethereum bridge
(`icons/CREDITS.md` says what those three are built on).

### The format, and what the store refuses

Hand-written SVG, **at most 3,072 bytes**. Drawing only:

- no `<script>`, no event attributes;
- no embedded picture or page (`<image>`, `<foreignObject>`), no `<use>`;
- no text, no fonts, no `<style>`, no animation, no links;
- nothing from outside the file: no `href`, no address of any kind. The
  one reference allowed is `url(#…)` to a gradient of the file itself.

The store shows an icon only as a picture (an `<img>`: never put into the
page), from its own host, sandboxed. A file that is over the size or
breaks a rule is not shown at all: the card falls back to the app's first
letter on a tile (`query-service/src/listing.rs`, `svg_ok`).

## The banner: `appstore/img/banner.svg`

Shown wide at the top of the front page when the network features the
app. `viewBox="0 0 1200 500"`, the same format and rules, **at most 6,144
bytes**. The store lays the app's icon, name and line over its left
third, on a scrim: keep that third calm and put the drawing to the
right. No words.

## Screenshots: `appstore/img/screenshot-<n>.webp` (or `.png`, `.jpg`)

- Real captures of the app, 1 to 6, numbered from 1 without a gap.
- One shape for all of an app's screenshots: 1280 × 800 (16:10) for a
  page, or 750 × 1334 for a phone. The store shows them 320 points high
  in one frame, in a row that scrolls sideways.
- **At most 262,144 bytes each**; WebP at quality 80 puts a page capture
  well under 100,000.

## Budgets

| What | Budget |
|---|---|
| An icon | 3,072 bytes |
| A banner | 6,144 bytes |
| A screenshot | 262,144 bytes |
| The front page's first view: the document, script, style, the client plugin, and the icons and banners of what is in view | measured in `ui/e2e/look.mjs`; the network's rule is a page within 2 seconds |
