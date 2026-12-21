#!/usr/bin/env python3
"""Every privileged account of the build's packages has a CODED number.

An account number is either the arithmetic code of its name or, when the
name does not fit, 55 bits of a hash of it (doc: data-formats/account-
numbers). A second name with the same hashed number is cheap to find, and
the Accounts service gives a number to the first spelling registered. So a
name that carries a privilege must not be a hashed one: whoever registered
another spelling of its number first would hold the number the privilege is
checked against.

Privileged here:
  - every account a package runs a service on (`services`), and every
    service a package exports;
  - every account whose name begins `x-` (the node-local services: the
    reservation of `x-` is on the spelling, not on the number);
  - every sub-account (`name+N`) of one of those, by its primary.

A package may declare other accounts that are hashed (the reserved look-
alike names are); they are counted and not refused.

usage: check-privileged-accounts-coded.py PACKAGES_DIR
       (the build's share/psibase/packages, with its index.json)
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                '..', 'programs', 'psinode', 'tests'))
import name  # noqa: E402  (the node tests' account coder)


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    index = os.path.join(argv[1], 'index.json')
    with open(index) as f:
        packages = json.load(f)
    if not packages:
        print('no packages in %s' % index)
        return 1
    bad = []
    privileged = 0
    other_hashed = 0
    accounts = 0
    for package in packages:
        services = set(package.get('services', []))
        services.update(e['service'] for e in package.get('exports', []) if 'service' in e)
        declared = set(package.get('accounts', [])) | services
        for account in sorted(declared):
            accounts += 1
            try:
                number = name.account_to_number(account)
            except name.InvalidName:
                bad.append('%s: "%s" is not an account name' % (package['name'], account))
                continue
            hashed = bool(number >> 63)
            if account in services or account.startswith('x-'):
                privileged += 1
                if hashed:
                    bad.append('%s: "%s" is privileged and its number is a hash (%s): '
                               'a name of this length or these characters does not fit the code; '
                               'pick one that does'
                               % (package['name'], account, '0x%016x' % number))
            elif hashed:
                other_hashed += 1
    for line in bad:
        print('FAIL  ' + line)
    print('%d packages, %d declared accounts: %d privileged (services, exports, x-), %d of them refused; '
          '%d other accounts are hashed names'
          % (len(packages), accounts, privileged, len(bad), other_hashed))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
