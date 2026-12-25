from psinode import Action, PrivateKey, Transaction, TransactionError, Service, push_reply_trace
import time
import json
import psio

def own(account):
    """an account's own balance, as an address of the token service"""
    return {"trustee": account, "beneficiary": account, "kind": 0, "tag": "0"}

def code_not_compressed(module):
    """A module as code, NOT compressed: one Brotli stream whose meta-blocks hold the module's
    bytes as they are (3 bytes before every 64 KiB, and one at the end). The same bytes as
    `psibase::code_not_compressed` gives (rust/psibase_code); doc/consensus/claims.md, section 5."""
    if not module:
        return bytes([0b110])
    code = bytearray()
    for at in range(0, len(module), 1 << 16):
        piece = module[at:at + (1 << 16)]
        less_one = len(piece) - 1
        # The first meta-block comes after the stream's own first bit.
        head = (less_one << 4) | (1 << 20) if at == 0 else (less_one << 3) | (1 << 19)
        code += head.to_bytes(3, 'little') + piece
    code.append(0b11)
    return bytes(code)

def set_code_args(service, module):
    """The arguments of setcode's `setCode` that give `service` the module `module` (as it was
    built): the code is the module in a stream, not compressed, and the size stated is its own."""
    return {'service': service, 'vmType': 0, 'vmVersion': 0, 'inflatedSize': len(module),
            'code': code_not_compressed(module).hex().upper()}

def transfer_args(sender, receiver, token, amount, memo=""):
    """the arguments of a transfer between two accounts' own balances"""
    return {"token_id": token, "from": own(sender), "to": own(receiver), "amount": {"value": amount},
            "memo": memo, "data": "", "flags": 0, "terms": 0}

class Tokens(Service):
    service = 'tokens'
    def transfer(self, sender, receiver, token, amount, memo):
        self.push_action(sender, 'transfer', transfer_args(sender, receiver, token, amount, memo))
    def balance(self, account, token, token_auth=None):
        # An own balance is read by the account itself: token_auth is its login token.
        result = self.graphql('query { address(tokenId: %d, trustee: "%s", beneficiary: "%s", kind: 0, tag: "0") { amount } }' % (token, account, account), token=token_auth)
        row = result['address']
        return int(row['amount']) if row is not None else 0

class Transact(Service):
    service = 'transact'
    def push_transaction(self, trx, keys=[], wait_for="block"):
        packed = self.api.pack_signed_transaction(trx, keys)
        with self.post('/push_transaction?wait_for=%s' % wait_for, headers={'Content-Type': 'application/octet-stream'}, data=packed) as response:
            return push_reply_trace(response)
    def push_action(self, sender, service, method, data, timeout=None, flags=0, keys=[]):
        tapos = self.api.get_tapos(timeout=timeout, flags=flags)
        return self.push_transaction(Transaction(tapos, actions=[Action(sender, service, method, data)], claims=[]), keys)
    def login(self, account, timeout=10, keys=[]):
        import urllib3
        tapos = self.api.get_tapos(timeout=timeout, flags=1)
        # A login is known by the hash of its transaction, and may be used
        # once. Two for one account in the same second would otherwise be the
        # same transaction (gofractally/psibase#2441); a login's TaPoS is not
        # checked against a block, so this field is free to tell them apart.
        tapos['refBlockSuffix'] = time.time_ns() & 0xffffffff
        rootHost = urllib3.util.parse_url(self.api.url).host
        packed = self.api.pack_signed_transaction(Transaction(tapos, actions=[Action(account, self.service, 'loginSys', rawData=psio.to_pssz((rootHost,), tuple[str]))], claims=[]), keys)
        with self.post('/login', headers={'Content-Type': 'application/octet-stream', 'Accept': 'application/json'}, data=packed) as reply:
            reply.raise_for_status()
            return reply.json()['access_token']
    def get_jwt_key(self, token):
        with self.get('/jwt_key', headers={"Authorization": "Bearer " + token}) as reply:
            reply.raise_for_status()
            return reply.content

class Accounts(Service):
    service = 'accounts'
    KEEP_EXISTING = 0
    MATCH_EXISTING = 1
    REQUIRE_NEW = 2
    def new_account(self, name, auth_service='auth-any', mode=REQUIRE_NEW, *, sender='root'):
        self.push_action(sender, 'newAccount', {"name": name, "authService": auth_service,"mode": mode})
    def set_auth_service(self, account, auth_service):
        self.push_action(account, 'setAuthServ', {'authService': auth_service})

class AuthSig(Service):
    service = 'auth-sig'
    def set_key(self, account, key, set_auth=True):
        if isinstance(key, PrivateKey):
            key = key.spki_der()
        # One key: it is both the owner and the active key of the account.
        spec = {"key": key, "seq": 0, "verifier": None}
        keys = {"owner": spec, "active": spec}
        self.push_action(account, 'setKeys', keys)

        actions = [Action(account, self.service, 'setKeys', keys)]
        if set_auth:
            actions += [Action(account, Accounts.service, 'setAuthServ', {'authService': self.service})]
        self.api.push_transaction(Transaction(self.api.get_tapos(), actions=actions, claims=[]))

class StagedTx(Service):
    service = 'staged-tx'
    def get_staged(self, proposer=None):
        if proposer is not None:
            json = self.graphql( '''query {
              getStagedByProposer(proposer: "%s") {
                edges { node { id txid  } }
              }
            }''' % proposer)
            return [edge["node"] for edge in json["getStagedByProposer"]["edges"]]

    def accept(self, account, id_or_tx, txid=None, *, keys):
        if txid is None:
            id_ = id_or_tx['id']
            txid = id_or_tx['txid']
        self.push_action(account, 'accept', {"id": id_,  "txid": txid}, keys=keys)

class XHttp(Service):
    service = 'x-http'
    def register_server(self, service, server):
        with self.post('/register_server', json={"service": service, "server": server}) as reply:
            reply.raise_for_status()

class XAdmin(Service):
    service = 'x-admin'
    def get_admin_accounts(self):
        with self.get('/admin_accounts') as reply:
            reply.raise_for_status()
            return reply.json()
    def admin_login(self):
        with self.post('/admin_login') as reply:
            reply.raise_for_status()
            return reply.json()["access_token"]
    def get_config(self):
        with self.get('/config') as reply:
            reply.raise_for_status()
            return reply.json()
    def set_config(self, json):
        with self.put('/config', json=json) as reply:
            reply.raise_for_status()
    def install(self, file):
        from zipfile import ZipFile
        with ZipFile(file) as package:
            services = {}
            class Filenames:
                def __init__(self):
                    self.json = None
                    self.wasm = None
            for filename in package.namelist():
                if filename.startswith('service/') and filename.endswith('.json'):
                    service = filename.removeprefix('service/').removesuffix('.json')
                    services.setdefault(service, Filenames()).json = filename
                if filename.startswith('service/') and filename.endswith('.wasm'):
                    service = filename.removeprefix('service/').removesuffix('.wasm')
                    services.setdefault(service, Filenames()).wasm = filename
            for (service, filenames) in services.items():
                flags = ''
                if filenames.json is not None:
                    with package.open(filenames.json) as f:
                        info = json.load(f)
                    server = info.get('server')
                    if server is not None:
                        XHttp(self.api).register_server(service, server)
                    flagsList = info.get('flags', [])
                    if len(flagsList) != 0:
                        flags = '?' + '&'.join(f + '=1' for f in flagsList)
                if filenames.wasm is not None:
                    with package.open(filenames.wasm) as f:
                        with self.put('/services/' + service + flags, data=f, headers={'Content-Type': 'application/wasm'}) as reply:
                            reply.raise_for_status()
