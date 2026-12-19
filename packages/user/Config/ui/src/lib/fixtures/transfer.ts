/**
 * A `tokens.transfer`, packed (hex, as the staged-transaction query gives an action's `rawData`):
 * token 1, alice to bob, amount 18446744073709551615, memo "rent for December", 18 bytes of data
 * (00 11 22 ... ff 00 11), flags 0, terms 0.
 */
export const TRANSFER =
    "440000000100000000000000008f170900000000008f17090000000000000000000000000000c05d5c0000000000c05d5c000000000000000000440000004d0000005e000000000008ffffffffffffffff72656e7420666f7220446563656d62657200112233445566778899aabbccddeeff0011";

/**
 * Another, with an address that is long to read: token 1, from alice's balance to what `alice-bank` holds for
 * `bob-saving` under kind 255 with the largest tag (18446744073709551615), amount 5, no memo, no data.
 */
export const LONG_ADDRESS_TRANSFER =
    "440000000100000000000000008f170900000000008f17090000000000000000000000a091b1b217090000306a4fc1605cffffffffffffffffff440000004d0000004d0000000000080500000000000000";
