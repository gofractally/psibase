# LuckyBlock

A slot machine that mines. Pull the red handle: for up to three seconds
your browser makes tries in WebAssembly while the reels spin. Play for
points on your own, or sign in and the same spins mine the network's
token.

## Points

- **Two alike anywhere** score. Three alike pay more. Three different
  score nothing.
- **About 12.05% of spins** pay, on every device. A longer spin pays
  more.
- Points stay on your device. They cost nothing and have no value.

The frequencies are those of a
[three-credit table](https://easy.vegas/games/slots/par_sheets/Blazing7s.pdf):
the top award, 5,000 points per 1,000 tries, comes about once in 93,312
spins.

## Mining the network's token

Every seven minutes the network opens a round, with a pot of its token
and a program made for that round alone. A try runs the round's program
and hashes what it gives. A try good enough is a **lucky block**.

The page sends your lucky blocks together. The network checks each one
by running the round's program itself, and the round's pot is shared
among its lucky blocks, a better one counting for more.

**Rewards** shows what you earned and what you hold in rounds still
open. **Collect** pays it to your balance once a round has closed,
fourteen minutes after it opened.

## Good to know

- Spins use processor time and battery. **Auto pull** is optional.
  **Stop**, or hiding the tab, ends a spin at once.
- Sending lucky blocks and collecting are transactions of your account
  and use its resources.
- What a lucky block is paid depends on everybody's in its round. No
  amount is promised.
