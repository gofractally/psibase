#!/usr/bin/env python3
"""Writes secret-text-vectors.json, the test vectors for 32 secret bytes
written as one line of text (rust/psibase/src/secret_text.rs):

    base58( kind || secret[32] || check[4] )
    check = the first four bytes of SHA-256(SHA-256(kind || secret))

This is deliberately not an implementation that anything else uses: hashlib
and integer arithmetic only, so that the vectors are an independent statement
of the form. The Rust test (rust/psibase/tests/secret_text.rs) only READS the
file; so will the TypeScript one when there is one. Before it writes anything
it checks itself against two private keys in Bitcoin's wallet import format
that are published on the Bitcoin wiki (a WIF is this form with the kind 0x80).

    python3 secret-text-vectors.py            # rewrites secret-text-vectors.json beside it
    python3 secret-text-vectors.py --check    # fails if the file is not current

The second is a test of every build (secret-text-vectors-current, in
rust/CMakeLists.txt).
"""
import hashlib
import json
import pathlib
import sys

ALPHABET = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'

# The kinds, as secret_text.rs lists them: byte, whether it is a private key
# of a wallet format (which may carry the flag byte 0x01 before the check).
# Every byte from 0x80 up is taken for a key's, listed here or not.
FAVOR_REQUEST = 0x46
KINDS = [
    (FAVOR_REQUEST, False),
    (0x80, True),   # Bitcoin's wallet import format
    (0xEF, True),   # the same, test networks
    (0xB0, True),   # Litecoin's
    (0x9E, True),   # Dogecoin's
    (0xCC, True),   # Dash's
]


def base58(data):
    number = int.from_bytes(data, 'big')
    digits = ''
    while number:
        number, remainder = divmod(number, 58)
        digits = ALPHABET[remainder] + digits
    zeros = len(data) - len(data.lstrip(b'\0'))
    return '1' * zeros + digits


def check(payload):
    return hashlib.sha256(hashlib.sha256(payload).digest()).digest()[:4]


def text(kind, secret, flag=b''):
    payload = bytes([kind]) + secret + flag
    return base58(payload + check(payload))


def secret_of(label):
    """32 bytes that anybody can make again: SHA-256 of a label."""
    return hashlib.sha256(label.encode()).digest()


def replaced(string, at, by=None):
    """The string with one character replaced by another of the alphabet."""
    old = string[at]
    new = by or ALPHABET[(ALPHABET.index(old) + 1) % 58]
    return string[:at] + new + string[at + 1:]


def vectors():
    # Published on https://en.bitcoin.it/wiki/Wallet_import_format
    wiki = bytes.fromhex('0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d')
    assert text(0x80, wiki) == '5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ'
    assert text(0x80, wiki, b'\x01') == 'KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617'

    secrets = [
        ('zeros', bytes(32)),
        ('ones', b'\xff' * 32),
        ('leading-zero-bytes', bytes(5) + secret_of('leading zero bytes')[5:]),
        ('trailing-zero-bytes', secret_of('trailing zero bytes')[:27] + bytes(5)),
        ('counting', bytes(range(32))),
        ('label-a', secret_of('secret text vector a')),
        ('label-b', secret_of('secret text vector b')),
        ('label-c', secret_of('secret text vector c')),
    ]

    # More secrets, a chain of SHA-256 with zero bytes at the front of every
    # fourth: for the kinds that are secrets (a key's text is only ever
    # refused, and eight of each are enough for that).
    chain = []
    link = secret_of('secret text vector chain')
    for n in range(56):
        link = hashlib.sha256(link).digest()
        chain.append((f'chain-{n:02}', bytes(1 + n % 7) + link[1 + n % 7:] if n % 4 == 0 else link))

    valid = []
    for kind, key in KINDS:
        for name, secret in secrets + ([] if key else chain):
            valid.append({
                'name': f'{kind:02x}-{name}',
                'kind': kind,
                'secret': secret.hex(),
                'text': text(kind, secret),
            })
    for entry in valid:
        assert len(entry['text']) == 51, entry

    # The first character of every text of a kind: the same for every secret.
    kinds = []
    for kind, key in KINDS:
        firsts = {text(kind, bytes(32))[0], text(kind, b'\xff' * 32)[0]}
        assert len(firsts) == 1, (kind, firsts)
        kinds.append({'kind': kind, 'key': key, 'first': firsts.pop()})

    favor = text(FAVOR_REQUEST, secret_of('secret text vector a'))
    # What a pasted line has at its ends: white space, Unicode's too (the
    # no-break space of a page, the wide space of East Asian text, the line
    # and paragraph separators), and the characters of no width.
    spaces = '\x0b\x0c\u0085\u00a0\u1680\u2003\u2028\u2029\u202f\u205f\u3000'
    no_width = '\u200b\u200c\u200d\u200e\u200f\u2060\ufeff'
    whitespace = [
        {'name': 'newline-after', 'text': favor + '\n', 'kind': FAVOR_REQUEST, 'same_as': favor},
        {'name': 'spaces-around',
         'text': '  ' + favor + ' \t\r\n', 'kind': FAVOR_REQUEST, 'same_as': favor},
        {'name': 'no-break-spaces-around',
         'text': '\u00a0' + favor + '\u00a0', 'kind': FAVOR_REQUEST, 'same_as': favor},
        {'name': 'every-other-space-around',
         'text': spaces + favor + spaces[::-1], 'kind': FAVOR_REQUEST, 'same_as': favor},
        {'name': 'a-zero-width-space-after',
         'text': favor + '\u200b', 'kind': FAVOR_REQUEST, 'same_as': favor},
        {'name': 'every-character-of-no-width-around',
         'text': no_width + favor + no_width[::-1], 'kind': FAVOR_REQUEST, 'same_as': favor},
    ]

    key = secret_of('secret text vector key')
    refused = [
        # (name, what is read, expecting, why)
        ('empty', '', FAVOR_REQUEST, 'length'),
        ('only-spaces', '   ', FAVOR_REQUEST, 'length'),
        ('space-inside', favor[:20] + ' ' + favor[20:], FAVOR_REQUEST, 'character'),
        ('a-zero', replaced(favor, 10, '0'), FAVOR_REQUEST, 'character'),
        ('a-capital-o', replaced(favor, 10, 'O'), FAVOR_REQUEST, 'character'),
        ('a-capital-i', replaced(favor, 10, 'I'), FAVOR_REQUEST, 'character'),
        ('a-small-l', replaced(favor, 10, 'l'), FAVOR_REQUEST, 'character'),
        ('not-ascii', favor[:10] + '\u00e9' + favor[11:], FAVOR_REQUEST, 'character'),
        ('hex-64-digits', secret_of('secret text vector a').hex(), FAVOR_REQUEST, 'character'),
        ('hex-64-digits-without-a-zero', '5e' * 32, FAVOR_REQUEST, 'length'),
        ('one-character-wrong', replaced(favor, 25), FAVOR_REQUEST, 'check'),
        ('last-character-wrong', replaced(favor, 50), FAVOR_REQUEST, 'check'),
        ('first-character-wrong', replaced(favor, 0, '4'), FAVOR_REQUEST, 'check'),
        ('two-swapped', favor[:30] + favor[31] + favor[30] + favor[32:], FAVOR_REQUEST, 'check'),
        ('too-short-by-far', favor[:40], FAVOR_REQUEST, 'length'),
        ('too-long', favor + favor[:2], FAVOR_REQUEST, 'length'),
        # A private key, of a wallet that is listed or of one that is not
        # (0x97 and 0xFF are nobody's that we know): every byte from 0x80 up.
        ('a-private-key-uncompressed', text(0x80, key), FAVOR_REQUEST, 'private-key'),
        ('a-private-key-compressed', text(0x80, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        ('a-test-network-key-uncompressed', text(0xEF, key), FAVOR_REQUEST, 'private-key'),
        ('a-test-network-key-compressed', text(0xEF, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        ('a-litecoin-key-compressed', text(0xB0, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        ('a-dogecoin-key-uncompressed', text(0x9E, key), FAVOR_REQUEST, 'private-key'),
        ('a-dash-key-compressed', text(0xCC, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        ('the-wiki-private-key',
         '5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ', FAVOR_REQUEST, 'private-key'),
        ('a-key-of-a-wallet-that-is-not-listed', text(0x97, key), FAVOR_REQUEST, 'private-key'),
        ('a-key-of-a-wallet-that-is-not-listed-compressed',
         text(0x97, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        ('the-last-byte-there-is', text(0xFF, key), FAVOR_REQUEST, 'private-key'),
        ('the-last-byte-there-is-compressed',
         text(0xFF, key, b'\x01'), FAVOR_REQUEST, 'private-key'),
        # Below 0x80 it is no key: a code of some other kind, by its byte.
        ('a-kind-nobody-has', text(0x47, key), FAVOR_REQUEST, 'other:71'),
        ('the-last-byte-that-is-no-key', text(0x7F, key), FAVOR_REQUEST, 'other:127'),
        ('the-last-byte-that-is-no-key-with-a-flag-byte',
         text(0x7F, key, b'\x01'), FAVOR_REQUEST, 'length'),
        ('a-favor-secret-with-a-flag-byte',
         text(FAVOR_REQUEST, key, b'\x01'), FAVOR_REQUEST, 'length'),
        ('a-key-with-a-flag-that-is-not-01', text(0x80, key, b'\x02'), FAVOR_REQUEST, 'length'),
        ('a-key-of-a-wallet-that-is-not-listed-with-a-flag-that-is-not-01',
         text(0x97, key, b'\x00'), FAVOR_REQUEST, 'length'),
        ('a-kind-nobody-has-with-a-flag-byte', text(0x47, key, b'\x01'), FAVOR_REQUEST, 'length'),
        # Asked for what is not a kind of secret, nothing is read: not a
        # private key's bytes where a key's byte is asked for, not a secret
        # where a key's is, not a text of a byte that has no line.
        ('a-private-key-where-a-key-is-asked-for', text(0x80, key), 0x80, 'asked:128'),
        ('a-compressed-private-key-where-a-key-is-asked-for',
         text(0x80, key, b'\x01'), 0x80, 'asked:128'),
        ('a-litecoin-key-where-a-litecoin-key-is-asked-for', text(0xB0, key), 0xB0, 'asked:176'),
        ('a-favor-secret-where-a-key-is-asked-for', favor, 0x80, 'asked:128'),
        ('a-kind-nobody-has-where-it-is-asked-for', text(0x47, key), 0x47, 'asked:71'),
        ('a-key-that-is-not-listed-where-it-is-asked-for', text(0x97, key), 0x97, 'asked:151'),
        ('not-a-text-at-all-where-a-key-is-asked-for', 'O0Il', 0xEF, 'asked:239'),
        # What is trimmed at the ends is a wrong character inside.
        ('a-no-break-space-inside', favor[:20] + '\u00a0' + favor[20:], FAVOR_REQUEST, 'character'),
        ('a-zero-width-space-inside',
         favor[:20] + '\u200b' + favor[20:], FAVOR_REQUEST, 'character'),
    ]
    # Not the one way of writing it: a '1' in front is a zero byte in front,
    # and a longer text whose number is the same in the 312 bits a reader may
    # keep of it (the reader refuses by length before it counts).
    whole = bytes([FAVOR_REQUEST]) + secret_of('secret text vector a')
    number = int.from_bytes(whole + check(whole), 'big') + 2**312
    wrapped = ''
    while number:
        number, remainder = divmod(number, 58)
        wrapped = ALPHABET[remainder] + wrapped
    assert len(wrapped) > 52
    # (With the zero byte in front the bytes are one more, and the check at
    # their end is not the check of all that is before it.)
    refused.append(('a-1-in-front-of-a-secret', '1' + favor, FAVOR_REQUEST, 'check'))
    refused.append(('a-longer-text-of-the-same-number-in-312-bits',
                    wrapped, FAVOR_REQUEST, 'length'))
    # Two bytes more than a secret, with a check that fits them, in no more
    # characters than a key has: three zero bytes in front and a small one
    # after them.
    longer = bytes(3) + bytes([1]) + secret_of('secret text vector longer')[:31]
    longer = base58(longer + check(longer))
    assert len(longer) <= 52 and longer.startswith('111'), longer
    refused.append(('two-bytes-more-with-a-check-that-fits', longer, FAVOR_REQUEST, 'length'))
    one_missing = favor[:25] + favor[26:]
    refused.append(('one-character-missing', one_missing, FAVOR_REQUEST, 'check-or-length'))

    return {
        'description': 'Vectors for 32 secret bytes written as text '
                       '(rust/psibase/src/secret_text.rs): base58(kind || secret || check). '
                       'Written by secret-text-vectors.py beside this file, which shares no code '
                       'with any implementation; the tests only read it. Do not edit by hand.',
        'length': 51,
        'kinds': kinds,
        'valid': valid,
        'whitespace': whitespace,
        'refused': [{'name': n, 'text': t, 'expecting': e, 'why': w} for n, t, e, w in refused],
    }


def main():
    path = pathlib.Path(__file__).with_name('secret-text-vectors.json')
    # Bytes, read and written: the same on every machine, whatever it makes
    # of a line's end or takes for its text encoding.
    current = (json.dumps(vectors(), indent=1, ensure_ascii=True) + '\n').encode('ascii')
    if '--check' in sys.argv[1:]:
        if not path.exists() or path.read_bytes() != current:
            sys.exit(f'{path.name} is not current: run secret-text-vectors.py')
        return
    path.write_bytes(current)


if __name__ == '__main__':
    main()
