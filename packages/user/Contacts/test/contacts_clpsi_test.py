#!/usr/bin/env python3
"""The contacts app under the terminal client, against a node
(gofractally/psibase#2436). Not in ctest: it needs a built node, `clpsi`
and the modules, as `rust/clpsi/tests/wallet_test.py` does, whose chain,
vaults and helpers this uses.

NOT RUN YET (7 December 2026): written with the app, and the machine's
one place for a live chain was taken for the whole time. Until it has
run, nothing here is evidence; the first run may also find that a check
expects the wrong form of an answer (how `clpsi call` writes a result).

What it is to show that the plugin's own tests (a played host) cannot:

  K1  the package installs; the account `contacts` serves its client
      plugin and its terminal view, and its service answers whether an
      account exists (the one query the plugin makes);
  K2  a contact is added, changed and removed through the real host: the
      plugin's query goes to the node, the list is a persistent table the
      host keeps;
  K3  the list is there in a new session (new plugin instances), and is
      NOT there for another user of the same network;
  K4  export on one "device" (a client home), import on another;
  K5  the terminal view draws the list;
  K6  another app's plugin (the echo plugin as `shop`) does not read the
      list; it gets the one contact the user chooses (`pick`), and a name
      resolved only once the user allowed it.

Environment: as wallet_test.py (CLPSI, CLPSI_NODE, CLPSI_APPS, CLPSI_PORT,
CLPSI_CHAIN, CLPSI_HOST), and

  CONTACTS_PACKAGES  a package source that has Contacts.psi (a directory
                     with an index.json)                [CLPSI_NODE's own]
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..', '..', '..', 'rust', 'clpsi', 'tests'))
import wallet_test as w  # noqa: E402

check, PAGE = w.check, {'page': {'first': 50}}


class User(w.User):
    def __init__(self, name):
        super().__init__(name)
        self.dev = self.dev + ['--dev', 'contacts=' + w.APPS + '/contacts']

    def create(self):
        """A key in a vault of its own, an account made with it, signed in.
        (No tokens: contacts sends no transaction.)"""
        public = self.clpsi('key', 'generate', self.name)
        path = self.home + '/%s.pub' % self.name
        open(path, 'w').write(public.strip() + '\n')
        w.psibase('create', '-k', path, self.name)
        w.push([{'sender': 'prod', 'service': 'genesis', 'method': 'release', 'data': {'to': self.name, 'amount': {'value': 1000000}}}])
        out = self.clpsi('login', self.name)
        check('signed in as ' + self.name in out, '%s signs in' % self.name)

    def contacts(self):
        return [e['node'] for e in self.call('contacts', 'contacts', PAGE)['edges']]

    def shown(self):
        return ['%s/%s' % (c['nickname'], c['account']) for c in self.contacts()]


def main():
    w.boot()
    try:
        source = os.environ.get('CONTACTS_PACKAGES', w.NODE + '/share/psibase/packages')
        w.psibase('install', '--package-source', source, '--package-source', w.NODE + '/share/psibase/packages', '-y', 'Contacts')
        alice, bob = User('alice'), User('bob')
        alice.create()
        bob.create()

        print('K1: the package; the service answers whether an account exists')
        check(alice.call('contacts', 'status') == {'contacts': 0, 'profiles_on': False, 'profiles_refused': False, 'waiting': 0},
              'a new user has no contacts, and names from Profiles are off')

        print('K2: a contact is added, changed and removed')
        check(alice.call('contacts', 'add', {'account': 'bob', 'nickname': 'Buddy', 'note': 'owes me lunch'}) == {'problem': '', 'text': ''},
              'bob exists (the node said so): he is a contact')
        none = alice.call('contacts', 'add', {'account': 'nobodyhere', 'nickname': '', 'note': ''})
        check(none == {'problem': 'no-such-account', 'text': 'There is no account named nobodyhere on this network.'},
              'an account that does not exist is not taken: ' + none['text'])
        check(alice.call('contacts', 'add', {'account': 'prod', 'nickname': 'buddy', 'note': ''})['problem'] == 'nickname-taken', 'a nickname is one contact\'s')
        check(alice.call('contacts', 'add', {'account': 'prod', 'nickname': 'Alice', 'note': ''})['problem'] == 'nickname-is-an-account',
              'a nickname is not another account\'s name (alice is an account of the network)')
        check(alice.call('contacts', 'add', {'account': 'prod', 'nickname': '', 'note': 'the producer'})['problem'] == '', 'a second contact')
        check(alice.shown() == ['Buddy/bob', '/prod'], 'the list, by the name shown: %s' % alice.shown())
        check(alice.call('contacts', 'edit', {'account': 'prod', 'nickname': 'Anvil', 'note': ''})['problem'] == '', 'a contact is changed')
        check(alice.shown() == ['Anvil/prod', 'Buddy/bob'], 'and the order follows the nickname')
        check(alice.call('contacts', 'resolve', {'text': 'buddy'}) == 'bob', 'a nickname resolves to its account')
        check(alice.call('contacts', 'resolve', {'text': 'alice'}) == 'alice', 'an account of the network resolves to itself')
        check(alice.call('contacts', 'resolve', {'text': 'nobodyhere'}) is None, 'what is neither resolves to nothing')
        found = [e['node']['account'] for e in alice.call('contacts', 'find', {'prefix': 'an', 'page': {'first': 10}})['edges']]
        check(found == ['prod'], 'found by the beginning of a nickname')

        print('K3: the list outlives the session, and is one user\'s')
        alice.new_session()
        check(alice.shown() == ['Anvil/prod', 'Buddy/bob'], 'new plugin instances: the list is what the host kept')
        check(bob.shown() == [], 'another user of the same network has a list of his own: empty')
        check(alice.call('contacts', 'remove', {'account': 'prod'})['problem'] == '', 'a contact is removed')
        alice.new_session()
        check(alice.shown() == ['Buddy/bob'], 'and stays removed')

        print('K4: export here, import on another device')
        text = alice.call('contacts', 'export_list')
        check('"format": "psibase-contacts"' in text and '"account": "bob"' in text, 'the list as a text')
        imported = bob.call('contacts', 'import_list', {'text': text.replace('"bob"', '"alice"'), 'replace': False})
        check((imported['added'], imported['skipped']) == (1, []), 'the text, brought in elsewhere: %s' % json.dumps(imported))
        check(bob.shown() == ['Buddy/alice'], 'with its nickname and note')
        lines = bob.call('contacts', 'import_list', {'text': 'prod, The Producer, makes blocks\nnobodyhere\n', 'replace': False})
        check((lines['added'], [s['problem'] for s in lines['skipped']]) == (1, ['no-such-account']), 'plain lines, and what was left out is said')

        print('K5: the terminal view')
        screen = alice.headless('until:Buddy dump', size='120x30', app='contacts')
        check('Your contacts   1 contact · kept on this device only' in screen and 'owes me lunch' in screen, 'the list on a terminal')
        w.show('alice, in Contacts', screen.split('----\n')[0])

        print('K6: another app gets one contact the user picks, a name only when allowed, and never the list')
        peek = alice.call('shop', 'peek', {'to': 'contacts', 'method': 'contacts'})
        check(peek == [False, "this is for the Contacts app's own view"], 'the shop\'s plugin does not read the list: %s' % peek[1])
        asked = alice.call('shop', 'contact_from', {'to': 'contacts', 'text': ''})
        check(asked[0] is False and asked[1].startswith('needs-user: contacts shop-pick-'), 'the shop asks for a contact: the user decides, in Contacts: ' + asked[1])
        waiting = [e['node'] for e in alice.call('contacts', 'requests', PAGE)['edges']]
        check([(r['app'], r['what']) for r in waiting] == [('shop', 'pick')], 'the request is on record: which app (the broker\'s word), for what')
        alice.call('contacts', 'choose', {'id': waiting[0]['id'], 'account': 'bob'})
        check(alice.call('shop', 'contact_from', {'to': 'contacts', 'text': ''}) == [True, 'bob'], 'the user chose bob: the shop gets bob')
        again = alice.call('shop', 'contact_from', {'to': 'contacts', 'text': ''})
        check(again[0] is False and again[1].startswith('needs-user: '), 'a choice is taken once: the next call asks again')
        waiting = [e['node'] for e in alice.call('contacts', 'requests', PAGE)['edges']]
        alice.call('contacts', 'choose', {'id': waiting[0]['id'], 'account': ''})
        check(alice.call('shop', 'contact_from', {'to': 'contacts', 'text': ''}) == [False, 'declined: you chose no contact'], 'nobody chosen: declined')

        asked = alice.call('shop', 'contact_from', {'to': 'contacts', 'text': 'buddy'})
        check(asked[0] is False and asked[1].startswith('needs-user: contacts shop-resolve-'), 'the shop asks what "buddy" stands for: the user decides first')
        waiting = [e['node'] for e in alice.call('contacts', 'requests', PAGE)['edges']]
        alice.call('contacts', 'answer_request', {'id': waiting[0]['id'], 'allow': True})
        check(alice.call('shop', 'contact_from', {'to': 'contacts', 'text': 'buddy'}) == [True, 'bob'], 'allowed: "buddy" is bob')
        check(alice.call('shop', 'peek', {'to': 'contacts', 'method': 'contacts'})[0] is False, 'and it still does not read the list')
        alice.call('contacts', 'revoke', {'app': 'shop'})
        check(alice.call('shop', 'contact_from', {'to': 'contacts', 'text': 'buddy'})[0] is False, 'taken back: asked about again')
        print('contacts: ' + w.counted())
    finally:
        if '--keep' not in sys.argv:
            for user in w.USERS:
                user.new_session()
                user.clpsi('vault', 'stop', ok=False)
            w.stop()


if __name__ == '__main__':
    main()
