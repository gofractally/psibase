import shutil
import socket
import sys
import threading
import http.client
import urllib3
import requests
import subprocess
import os
import tempfile
import time
import datetime
import calendar
from hashlib import sha256
from collections import namedtuple
import json
import psio
from psibase import Action, Claim, Transaction, SignedTransaction, ServiceSchema
import psibase

class _LocalConnection(urllib3.connection.HTTPConnection):
    def __init__(self, *args, **kwargs):
        self.socketpath = kwargs.pop('socketpath', None)
        super().__init__(*args, **kwargs)
    def connect(self):
        self.sock = socket.socket(family=socket.AF_UNIX)
        self.sock.connect(self.socketpath)
        # (API.request: a request that failed on a socket opened for it is
        # not the keep-alive race. A pool's connection object connects
        # again after a close, so the pool's own count does not say.)
        key = (self.socketpath, self.host)
        with _connects_lock:
            _connects[key] = _connects.get(key, 0) + 1
    def getresponse(self, *args, **kwargs):
        response = super().getresponse(*args, **kwargs)
        # When the node last answered this host, and the idle timeout it
        # announced then ("Keep-Alive: timeout=N"), if it keeps the
        # connection
        announced = None
        if 'close' not in (response.headers.get('Connection') or '').lower():
            for part in (response.headers.get('Keep-Alive') or '').split(','):
                name, _, value = part.strip().partition('=')
                if name.strip().lower() == 'timeout' and value.strip().isdigit():
                    announced = int(value)
        with _connects_lock:
            _replies[(self.socketpath, self.host)] = (time.monotonic(), announced)
        return response

# How many sockets were opened to (socket path, host), and its last reply:
# (when, announced idle timeout or None)
_connects = {}
_replies = {}
_connects_lock = threading.Lock()

class _LocalConnectionPool(urllib3.HTTPConnectionPool):
    ConnectionCls = _LocalConnection

def _key_normalizer(request_context):
    context = request_context.copy()
    del context['socketpath']
    return urllib3.poolmanager.key_fn_by_scheme['http'](context)

class _LocalPoolManager(urllib3.PoolManager):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.pool_classes_by_scheme = {'http':_LocalConnectionPool}
        self.key_fn_by_scheme = {'http': _key_normalizer}

class _LocalAdapter(requests.adapters.HTTPAdapter):
    def __init__(self, socketpath):
        self.socketpath = socketpath
        super().__init__()
    def init_poolmanager(self, connections, maxsize, block=False, **pool_kwargs):
        self.poolmanager = _LocalPoolManager(num_pools=connections, maxsize=maxsize, block=block, socketpath=self.socketpath)

class Cluster(object):
    '''Manages a cluster of psinode servers.'''
    def __init__(self, dir=None, **node_kw):
        '''
        Creates a new Cluster.

        If dir is None, the cluster will use a temporary directory.
        Addition keyword arguments will be used to construct every node.
        '''
        if dir is None:
            self.tempdir = tempfile.TemporaryDirectory()
            self.dir = self.tempdir.name
        else:
            self.dir = dir
        self.next_id = 0
        self.node_kw = node_kw
        self.nodes = {}
        # The producer names that a node of this cluster has been started
        # under. A name in here has signed before, as far as the harness
        # can know: see Node, new_producer.
        self.started_producers = set()
    def make_node(self, name=None, **kw):
        '''
        Creates a new Node in this cluster.

        If a name is not provided, the node will be a non-producing node.

        producer: the account the node produces as, where that is not its
        name (the node's name stays the name of its directory and host).
        '''
        producer = kw.pop('producer', name)
        if name is None:
            self.next_id = self.next_id + 1
            hostname = str(self.next_id)
        else:
            hostname = name
        for (k,v) in self.node_kw.items():
            kw.setdefault(k, v)
        kw.setdefault('started_producers', self.started_producers)
        result = Node(dir=os.path.join(self.dir, hostname), hostname=hostname, producer=producer, **kw)
        # (a node asks the others of its cluster to prove their keys:
        # API.prove_candidate_key)
        result.cluster = self
        self.nodes[hostname] = result
        return result
    def disconnected(self, *names, **kw):
        '''Create a set of nodes with no connections'''
        return tuple(self.make_node(name, **kw) for name in names)
    def star(self, *names, **kw):
        '''Create a star graph with the first node in the center'''
        nodes = [self.make_node(name, **kw) for name in names]
        center = nodes[0]
        for node in nodes[1:]:
            node.connect(center)
        return tuple(nodes)
    def ring(self, *names, **kw):
        '''Creates nodes connected in a ring'''
        nodes = [self.make_node(name, **kw) for name in names]
        prev = nodes[-1]
        for node in nodes:
            prev.connect(node)
            prev = node
        return tuple(nodes)
    def complete(self, *names, **kw):
        '''Creates a fully connected group of nodes'''
        nodes = [self.make_node(name, **kw) for name in names]
        for a in nodes:
            for b in nodes:
                if a.dir < b.dir:
                    a.connect(b)
        return tuple(nodes)
    def line(self, *names, **kw):
        '''Creates nodes connected in a line'''
        nodes = [self.make_node(name, **kw) for name in names]
        prev = nodes[0]
        for node in nodes[1:]:
            prev.connect(node)
            prev = node
        return tuple(nodes)
    def __enter__(self):
        if hasattr(self, 'tempdir'):
            self.tempdir.__enter__()
        return self
    def __exit__(self, exc_type, exc_value, traceback):
        for child in self.nodes.values():
            child.close()
        if hasattr(self, 'tempdir'):
            self.tempdir.__exit__(exc_type, exc_value, traceback)

# A producer without a key, as a key is written (below): no type, no bytes
_NO_KEY = {'service': '', 'rawData': ''}

def _producer_and_key(producer):
    '''A producer in the json form {"name", "auth"}: `auth` is its KEY, as
    the node's call for its keys answers one (the word of the key's type
    and the key's bytes), and no claim.'''
    if isinstance(producer, str):
        return {'name': producer, 'auth': dict(_NO_KEY)}
    elif isinstance(producer, Node):
        return {'name': producer.producer, 'auth': dict(_NO_KEY)}
    else:
        return producer

class ChainPackContext:
    '''Packs transactions, with the schemas of the services of a chain for the arguments of actions'''
    def __init__(self, api):
        self._api = api
        self._schemas = {}
    def pack_transaction(self, trx):
        '''The PSSZ of a Transaction. The arguments of its actions that are not packed yet are packed in place.'''
        for action in trx.actions:
            if action.rawData is None:
                action.rawData = self.pack_action_data(action.service, action.method, action.data)
        return psio.to_pssz(trx)
    def pack_action_data(self, service, method, data):
        '''The PSSZ of the arguments of an action: data is the object keyed by parameter name or the positional list'''
        function = self.get_schema(str(service)).actions.get(method.value)
        if function is None:
            raise Exception('Action not found: %s::%s' % (service, method))
        # Bytes are hex in I-JSON
        def hex_bytes(value):
            if isinstance(value, (bytes, bytearray)):
                return value.hex()
            raise TypeError('%s has no JSON text' % type(value).__name__)
        return function.params.json_to_pssz(json.dumps(data if data is not None else {}, default=hex_bytes))
    def get_schema(self, service):
        if service not in self._schemas:
            with self._api.get('/schema?service=%s' % service, service='packages') as reply:
                reply.raise_for_status()
                self._schemas[service] = ServiceSchema(reply.json())
        return self._schemas[service]

class TransactionError(Exception):
    def __init__(self, trace):
        super().__init__(trace['error'])
        self.trace = trace

def push_reply_trace(response):
    '''
    The trace of a push that reached its level, from the reply of
    push_transaction (a PushReply: packages/system/Transact/PUSH-LEVELS.md).

    Raise TransactionError if it did not (outcome trial_failed, failed or
    expired): its trace is the reply's, or {'error': words} if the reply has
    none. A node that ends the wait itself answers 503, which raises
    requests.HTTPError.
    '''
    response.raise_for_status()
    return reply_trace(response.json())

def reply_trace(reply):
    '''
    push_reply_trace for a caller that read the body itself: reply is the
    PushReply, or what a node says when it ends the wait (503: an outcome
    and words), as parsed JSON.
    '''
    trace = reply.get('trace')
    if reply['outcome'] != 'ok':
        words = reply.get('error') or reply['outcome']
        if trace is None:
            trace = {'error': words}
        elif not trace.get('error'):
            trace['error'] = words
        raise TransactionError(trace)
    return trace

class GraphQLError(Exception):
    def __init__(self, payload):
        msg = payload["errors"][0].get("message", "GraphQL error")
        super().__init__(msg)
        self.json = payload

# Which services verify signatures made with which kind of key. Each verifier
# service handles one kind of key; a kind of key has a default verifier and
# may have others that an account can choose instead. This mirrors
# psibase/verifier.hpp; nothing else in the tests should name a verifier for
# a key.
_VERIFIERS = {
    # key type: (allowed verifiers, the default first; AlgorithmIdentifier { id-ecPublicKey, namedCurve })
    'secp256k1': (['verify-k1'], bytes.fromhex('301006072a8648ce3d020106052b8104000a')),
    'secp256r1': (['verify-r1', 'verify-br1'], bytes.fromhex('301306072a8648ce3d020106082a8648ce3d030107')),
}

def allowed_verifiers_for_key_type(key_type):
    """The verifiers allowed for keys of this type ('secp256k1' or 'secp256r1'), the default first"""
    return list(_VERIFIERS[key_type][0])

def verifier_for_key_type(key_type):
    """The default verifier for keys of this type ('secp256k1' or 'secp256r1')"""
    return _VERIFIERS[key_type][0][0]

def allowed_verifiers(spki):
    """The verifiers allowed for the key whose DER SubjectPublicKeyInfo is
    spki, the default first; empty if no verifier accepts the key.
    Only the fixed encoding for each curve is accepted, holding an
    uncompressed or a compressed point."""
    spki = bytes(spki)
    for (services, algorithm) in _VERIFIERS.values():
        header = 2 + len(algorithm) + 3
        if len(spki) not in (header + 65, header + 33):
            continue
        point_size = len(spki) - header
        if (spki[0] == 0x30 and spki[1] == len(spki) - 2
                and spki[2:2 + len(algorithm)] == algorithm
                and spki[header - 3:header] == bytes([0x03, point_size + 1, 0x00])):
            return list(services)
    return []

def verifier_for(spki):
    """The default verifier for the key whose DER SubjectPublicKeyInfo is
    spki, or None if no verifier accepts the key."""
    services = allowed_verifiers(spki)
    return services[0] if services else None

def is_allowed_verifier(service, spki):
    """Whether service is one of the verifiers allowed for this key"""
    return service in allowed_verifiers(spki)

def checker_of(spki, chosen=None):
    """The ACCOUNT of the service that checks the key whose DER
    SubjectPublicKeyInfo is spki: the default for the key's type, or
    chosen where an account chose another of the allowed ones. An error
    where no verifier accepts the key, or chosen does not."""
    service = verifier_for(spki) if chosen is None else chosen
    if service is None:
        raise Exception("No verifier accepts this key")
    if not is_allowed_verifier(service, spki):
        raise Exception("%s does not verify this kind of key" % service)
    return service

def key_claim(checkers, spki, chosen=None):
    """The claim a TRANSACTION carries for the key whose DER
    SubjectPublicKeyInfo is spki. It names the code that checks the key by
    the hash of that code, all 32 bytes, as the node's list gives it
    (checkers: the answer of API.checkers, the code each checker account
    holds now): never by the checker's account. An error where the list
    has no entry for the key's checker account: nothing can be signed with
    the key on that chain, and no claim is formed any other way."""
    account = checker_of(spki, chosen)
    code_hash = checkers.get(psibase.AccountNumber.parse(account))
    if code_hash is None:
        raise Exception("this chain has no checker for that type of key (its node lists no code for `%s`): no transaction can be signed with such a key here" % account)
    return psibase.key_claim(code_hash, spki)

# The claim of a candidate that registers without a key: 32 zero bytes
# name no code
NO_CODE_CLAIM = {'verifier': bytes(32).hex(), 'rawData': ''}

def producer_claim(checkers, key):
    """The claim of a PRODUCER's key, in JSON. `key` is a key as the node's
    call for its keys answers it and as set_producers is given it
    ({'service', 'rawData'}): `service` is the word of the key's TYPE, the
    name of the type's checker account, and names no code. The claim names
    the code that account holds on this chain now, by the hash of that
    code, all 32 bytes (checkers: the answer of API.checkers). An error
    where the list has no entry for the account: no producer can have
    such a key on that chain, and no claim is formed any other way."""
    account = key['service']
    code_hash = checkers.get(psibase.AccountNumber.parse(account))
    if code_hash is None:
        raise Exception("this chain has no checker for that type of key (its node lists no code for `%s`): no producer can have such a key here" % account)
    return {'verifier': code_hash.hex(), 'rawData': key['rawData']}

# A secp256k1 private key as one line of text: Bitcoin's wallet import format
# (WIF), base58(version || secret[32] || [0x01] || check[4]). version is 0x80
# (mainnet) or 0xEF (Bitcoin's test networks); a trailing 0x01 asks for the
# compressed public key; check is the start of SHA-256(SHA-256(the rest)).
# This mirrors psibase/wif.hpp, which is the definition; both are tested
# against libraries/psibase/common/tests/wif-vectors.json.
_BASE58 = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'
_WIF_VERSIONS = {'mainnet': 0x80, 'testnet': 0xEF}
_K1_ORDER = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
_WIF_MESSAGES = {
    'bad-character': 'private key (WIF): contains a character that is not base58',
    'bad-length': 'private key (WIF): wrong length',
    'bad-checksum': 'private key (WIF): check digits do not match',
    'bad-version': 'private key (WIF): not a Bitcoin mainnet or testnet private key',
    'bad-flag': 'private key (WIF): malformed compression flag',
    'bad-secret': 'private key (WIF): not a valid secp256k1 key',
}

class WifError(ValueError):
    """Raised by wif_decode and wif_encode. reason is the first rule the
    string breaks, by the same name in every language."""
    def __init__(self, reason):
        super().__init__(_WIF_MESSAGES[reason])
        self.reason = reason

WifKey = namedtuple('WifKey', ['secret', 'compressed', 'network'])
WifKey.__doc__ = """What a WIF string holds: the 32-byte private key (0 < secret < the group
order), whether the string asks for the compressed public key, and
'mainnet' or 'testnet'"""
# The key must not end up in a log
WifKey.__repr__ = lambda self: 'WifKey(compressed=%r, network=%r)' % (self.compressed, self.network)

def _wif_check(payload):
    return sha256(sha256(payload).digest()).digest()[:4]

def wif_encode(secret, compressed=True, network='mainnet'):
    """The WIF string of a private key (32 bytes). Raises WifError('bad-secret')
    if the key is 0 or is not below the group order."""
    secret = bytes(secret)
    if len(secret) != 32 or not 0 < int.from_bytes(secret, 'big') < _K1_ORDER:
        raise WifError('bad-secret')
    payload = bytes([_WIF_VERSIONS[network]]) + secret + (b'\x01' if compressed else b'')
    number = int.from_bytes(payload + _wif_check(payload), 'big')
    # The version byte is never zero, so there are no leading zeros to write
    result = ''
    while number:
        (number, digit) = divmod(number, 58)
        result = _BASE58[digit] + result
    return result

def wif_decode(text):
    """Reads a WIF string. ASCII white space (space, tab, CR, LF) is ignored
    at the ends and is an error anywhere else. Raises WifError when the
    string breaks one of the rules."""
    text = text.strip(' \t\r\n')
    if any(ch not in _BASE58 for ch in text):
        raise WifError('bad-character')
    # No string of 37 or 38 bytes is longer than 52 characters
    if len(text) == 0 or len(text) > 52:
        raise WifError('bad-length')
    number = 0
    for ch in text:
        number = number * 58 + _BASE58.index(ch)
    # The bytes are the number without its leading zeros, preceded by one
    # zero byte for each leading '1' of the text
    data = bytes(len(text) - len(text.lstrip('1'))) + number.to_bytes((number.bit_length() + 7) // 8, 'big')
    if len(data) not in (37, 38):
        raise WifError('bad-length')
    (payload, check) = (data[:-4], data[-4:])
    if _wif_check(payload) != check:
        raise WifError('bad-checksum')
    if payload[0] not in (0x80, 0xEF):
        raise WifError('bad-version')
    if len(payload) == 34 and payload[33] != 0x01:
        raise WifError('bad-flag')
    secret = payload[1:33]
    if not 0 < int.from_bytes(secret, 'big') < _K1_ORDER:
        raise WifError('bad-secret')
    return WifKey(secret, len(payload) == 34, 'mainnet' if payload[0] == 0x80 else 'testnet')

def looks_like_wif(text):
    """Whether the text has the shape of a WIF string: 51 or 52 base58
    characters that start with 5, K, L, 9 or c, with optional white space
    around them. Cheap, and says nothing about whether the string is valid."""
    text = text.strip(' \t\r\n')
    return len(text) in (51, 52) and text[0] in '5KL9c' and all(ch in _BASE58 for ch in text)

class PrivateKey:
    # Whether claims name the compressed form of the public key. The chain
    # compares a claim with the stored key byte for byte, so this is part of
    # which key an account has. A key read from WIF uses the form the string
    # asks for; any other key uses the uncompressed point, as OpenSSL writes it.
    compressed = False
    def __init__(self, data=None):
        from cryptography.hazmat.primitives.asymmetric import ec
        from cryptography.hazmat.primitives.serialization import PublicFormat, Encoding, load_pem_private_key, load_der_private_key
        if data is None:
            # Software keys use secp256k1, which is the faster curve to verify
            self.private = ec.generate_private_key(ec.SECP256K1())
        elif isinstance(data, str) and looks_like_wif(data):
            key = wif_decode(data)
            self.private = ec.derive_private_key(int.from_bytes(key.secret, 'big'), ec.SECP256K1())
            self.compressed = key.compressed
        else:
            if isinstance(data, str):
                data = data.encode()
            try:
                self.private = load_pem_private_key(data, None)
            except ValueError:
                self.private = load_der_private_key(data, None)
            if not isinstance(self.private, ec.EllipticCurvePrivateKey) or not isinstance(self.private.curve, (ec.SECP256K1, ec.SECP256R1)):
                raise Exception("Only secp256k1 and P-256 keys are supported")
    def wif(self, compressed=None, network='mainnet'):
        """The key in WIF (secp256k1 only). compressed defaults to the form
        this key's claims use; pass True for the usual K.../L... string, which
        then signs for the compressed public key."""
        from cryptography.hazmat.primitives.asymmetric import ec
        if not isinstance(self.private.curve, ec.SECP256K1):
            raise Exception("Only secp256k1 keys have a WIF form")
        secret = self.private.private_numbers().private_value.to_bytes(32, 'big')
        return wif_encode(secret, self.compressed if compressed is None else compressed, network)
    def sign_prehashed(self, digest):
        from cryptography.hazmat.primitives.hashes import SHA256
        from cryptography.hazmat.primitives.asymmetric import ec, utils
        result = self.private.sign(digest, ec.ECDSA(utils.Prehashed(SHA256())))
        (r, s) = utils.decode_dss_signature(result)
        # The verifiers only accept the low-S form, s <= n/2. Older releases of
        # the cryptography package do not expose the group order.
        orders = {
            'secp256k1': 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141,
            'secp256r1': 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551,
        }
        curve = self.private.curve
        n = getattr(curve, 'group_order', None) or orders[curve.name]
        if s > n // 2:
            s = n - s
        return r.to_bytes(32, byteorder='big') + s.to_bytes(32, byteorder='big')
    verifier = None
    def with_verifier(self, verifier):
        """The same key, signing for an account that chose verifier for it
        (the verifier stored with the key in auth-sig) in place of the default for its type"""
        import copy
        result = copy.copy(self)
        result.verifier = verifier
        result.checker()
        return result
    def checker(self):
        """The ACCOUNT of the service that checks this key's signatures: the
        default for the key's type unless another was chosen with
        with_verifier. NOT WHAT A TRANSACTION'S CLAIM NAMES: that is the id
        of the code this account holds, which a signer reads from the node
        (key_claim, API.checkers)."""
        return checker_of(self.spki_der(), self.verifier)
    def pkcs8(self):
        from cryptography.hazmat.primitives.serialization import PrivateFormat, Encoding, NoEncryption
        return self.private.private_bytes(Encoding.PEM, PrivateFormat.PKCS8, NoEncryption()).decode()
    def spki(self):
        import base64
        body = base64.b64encode(self.spki_der()).decode()
        lines = [body[i:i + 64] for i in range(0, len(body), 64)]
        return '-----BEGIN PUBLIC KEY-----\n' + '\n'.join(lines) + '\n-----END PUBLIC KEY-----\n'
    def spki_der(self):
        from cryptography.hazmat.primitives.serialization import PublicFormat, Encoding
        public = self.private.public_key()
        if not self.compressed:
            return public.public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)
        # SEQUENCE { AlgorithmIdentifier, BIT STRING point }
        point = public.public_bytes(Encoding.X962, PublicFormat.CompressedPoint)
        algorithm = _VERIFIERS[self.private.curve.name][1]
        return bytes([0x30, len(algorithm) + 3 + len(point)]) + algorithm + bytes([0x03, len(point) + 1, 0x00]) + point

# Requests that were sent again because the node closed an idle kept-alive
# connection as they were sent (API.request, API._idle_close): one entry
# each, in order. A harness prints the count with its result; more than
# KEEPALIVE_RETRY_LIMIT in one process are not retried and fail as they
# would have without the rule (the node's idle close is meant to lose the
# race rarely: many retries are a fault to look at, not to hide).
keepalive_retries = []
KEEPALIVE_RETRY_LIMIT = 3
# How much earlier than the announced timeout a close is still the idle
# close: the node's timer starts when it has written its reply, the
# client's when it has read it, and the announced time is in whole seconds.
KEEPALIVE_MARGIN = 0.5
# How much later than the announced timeout a request can still meet the
# idle close: how late a loaded node looks at its timers.
KEEPALIVE_LATE = 2.0
_keepalive_lock = threading.Lock()

def _count_keepalive_retry(method, host, path, idle):
    '''Records a retry and says so; False if the process has had its share.'''
    with _keepalive_lock:
        allowed = len(keepalive_retries) < KEEPALIVE_RETRY_LIMIT
        if allowed:
            keepalive_retries.append({'method': method, 'host': host, 'path': path,
                                      'idle': round(idle[0], 3), 'timeout': idle[1]})
        count = len(keepalive_retries)
    what = '%s %s%s: the node closed the connection without a reply, %.3f s after its last reply on it (Keep-Alive: timeout=%d)' % (
        method, host, path.split('?')[0], idle[0], idle[1])
    if allowed:
        print('keep-alive retry %d (at most %d): %s; sent again on a new connection' % (count, KEEPALIVE_RETRY_LIMIT, what),
              file=sys.stderr, flush=True)
    else:
        print('keep-alive retry refused, %d already: %s' % (count, what), file=sys.stderr, flush=True)
    return allowed

class API:
    '''Provides an interface to the HTTP API of a psinode server based on requests'''
    def __init__(self, url, session=None):
        '''
        Initializes a new API object for url. If session is provided, it should
        be a requests Session object that will be used to handle all requests
        '''
        self.url = url
        if session is None:
            session = requests
        self.session = session

    # HTTP requests
    def _make_url(self, path, service=None):
        url = urllib3.util.parse_url(self.url)
        if service is not None:
            host = service + '.' + url.host
        else:
            host = url.host
        return urllib3.util.Url(url.scheme, url.auth, host, url.port, path).url
    def request(self, method, path, service=None, timeout=10, **kw):
        '''Makes an HTTP request and returns a Response. Other named parameters are passed through to requests.request.

        A request is sent a second time, once, in one case only: the node
        closed a kept-alive connection at its idle timeout while the
        request was on its way (see _idle_close). Every such retry is
        printed and counted in keepalive_retries, and after
        KEEPALIVE_RETRY_LIMIT of them in a process there are no more.
        '''
        url = self._make_url(path, service)
        if self.session is requests:
            return self.session.request(method, url, timeout=timeout, **kw)
        # How many sockets have been opened to each host so far: a request
        # that fails on a socket opened for it is not retried.
        socketpath = getattr(self.session.get_adapter(url), 'socketpath', None)
        with _connects_lock:
            opened = dict(_connects)
        started = time.monotonic()
        try:
            reply = self.session.request(method, url, timeout=timeout, **kw)
        except requests.exceptions.ConnectionError as e:
            failed = e.request.url if getattr(e, 'request', None) is not None else url
            host = urllib3.util.parse_url(failed).host
            idle = self._idle_close(e, (socketpath, host), opened, started)
            if idle is None or not _count_keepalive_retry(method, host, path, idle):
                raise
            reply = self.session.request(method, url, timeout=timeout, **kw)
        return reply
    def _idle_close(self, error, key, opened, started):
        '''Whether a failed request is the keep-alive race, and nothing
        else: (seconds idle, announced timeout), or None.

        The race: a node closes a connection that has had no request for
        its idle timeout (http-timeout; announced in every reply as
        "Keep-Alive: timeout=N"). A client that sends its next request at
        that moment sees an open connection, sends, and reads end of
        stream. The node did not execute the request: it closes an idle
        connection without reading it (C++ start_socket_timer; Rust
        psinode-http server.rs, where a request that is already there when
        the timer is looked at is served instead), so sending it again is
        safe for a POST too. (A pushed transaction is the same bytes again:
        the chain refuses a duplicate.)

        All of this must hold, so that no other dropped connection is
        taken for it:
        - nothing of a reply was received: the error is end of stream
          where the status line should be, or a broken pipe while sending;
        - the request went out on a connection that had been used before:
          no socket was opened to that host of that node while it was
          tried (by this or any other thread);
        - the last reply from that host of that node (to any connection
          of this process: _LocalConnection) announced an idle timeout, and the
          request was sent when that time had just passed: no earlier than
          KEEPALIVE_MARGIN before it and no later than KEEPALIVE_LATE
          after it. A connection that is closed earlier than the node
          said it would be is a fault, and is not retried; one that is
          found closed later was closed long ago, and the request went out
          on a new socket.
        '''
        cause = error.args[0] if error.args else None
        if not (isinstance(cause, urllib3.exceptions.ProtocolError) and len(cause.args) > 1
                and isinstance(cause.args[1], (http.client.RemoteDisconnected, BrokenPipeError))):
            return None
        with _connects_lock:
            if key[0] is None or key not in opened or _connects.get(key) != opened[key]:
                return None
            last, announced = _replies.get(key, (None, None))
        if last is None or announced is None:
            return None
        idle = started - last
        if not (announced - KEEPALIVE_MARGIN <= idle <= announced + KEEPALIVE_LATE):
            return None
        return (idle, announced)
    def head(self, path, service=None, **kw):
        '''HTTP HEAD request'''
        return self.request('HEAD', path, service, **kw)
    def get(self, path, service=None, **kw):
        '''HTTP GET request'''
        return self.request('GET', path, service, **kw)
    def post(self, path, service=None, **kw):
        '''HTTP POST request'''
        return self.request('POST', path, service, **kw)
    def put(self, path, service=None, **kw):
        '''HTTP PUT request'''
        return self.request('PUT', path, service, **kw)
    def patch(self, path, service=None, **kw):
        '''HTTP PATCH request'''
        return self.request('PATCH', path, service, **kw)
    def delete(self, path, service=None, **kw):
        '''HTTP DELETE request'''
        return self.request('DELETE', path, service, **kw)

    # Transaction processing
    def pack_transaction(self, trx):
        '''Pack a transaction and return the result as bytes'''
        return ChainPackContext(self).pack_transaction(trx)
    def pack_signed_transaction(self, trx, keys=[]):
        '''Pack a signed transactions and return the result as bytes'''
        trx = self.sign_transaction(trx, keys)
        if isinstance(trx, SignedTransaction):
            return psio.to_pssz(trx)
        elif isinstance(trx, str):
            return bytes.fromhex(trx)
        else:
            return trx
    def checkers(self):
        '''Which code checks each type of key on this chain now (GET
        /common/checkers): a dict from a checker's account
        (psibase.AccountNumber) to the hash of the code it holds (32
        bytes). Asked each time a transaction is signed and never kept: a
        hash of code the account no longer holds signs for nothing. An
        error if the node does not answer so: there is no other source of
        the hash a claim names, and a node without the list is not a
        reason to name the checker's account.'''
        no_list = "the node's /common/checkers does not give the checkers of this chain's keys"
        with self.get('/common/checkers') as result:
            if result.status_code != 200:
                raise RuntimeError('%s (HTTP %d: %s)' % (no_list, result.status_code, result.text.strip()))
            content_type = result.headers.get('Content-Type')
            if content_type != 'application/octet-stream':
                raise RuntimeError('%s (its reply is %s, not application/octet-stream)' % (no_list, content_type or 'of no stated type'))
            try:
                return psibase.unpack_checkers(result.content)
            except ValueError as e:
                raise RuntimeError('%s (%s)' % (no_list, e))
    def sign_transaction(self, trx, keys=[]):
        if isinstance(trx, Transaction):
            if keys:
                # Each key's claim names the code that checks it by the
                # hash of that code, read from this node now: never the
                # checker account's number
                checkers = self.checkers()
                trx.claims += [key_claim(checkers, key.spki_der(), key.verifier) for key in keys]
            if trx.claims:
                # The budget for its proofs: one check of a signature for
                # each claim, in the pair of the head it was built from
                head = self._head_named(trx.tapos)
                budget = psibase.claim_budget(head['claimGasLimit'], head['claimGasSetup'],
                                              [psibase.SIGNATURE_CHECK_GAS] * len(trx.claims))
                if budget is None:
                    raise Exception("the chain's limit for proofs does not cover %d claims" % len(trx.claims))
                trx.tapos.claimBudget = budget
            named = self._block_id_named(trx.tapos) if keys else None
            trx = self.pack_transaction(trx)
            signatures = []
            if keys:
                # What a key signs: the hash over the transaction's id and
                # the whole id of the block it names
                digest = psibase.signed_hash(named, sha256(trx).digest())
                signatures = [key.sign_prehashed(digest) for key in keys]
            return SignedTransaction(trx, signatures)
        else:
            if len(keys) != 0:
                raise Exception("Transaction is already signed")
            return trx
    def push_transaction(self, trx, keys=[], wait_for="block"):
        '''
        Push a transaction to the chain and return the transaction trace
        once it is in a published block (wait_for: none, speculative, block
        or final)

        Raise TransactionError if the transaction fails
        '''
        packed = self.pack_signed_transaction(trx, keys)
        with self.post('/push_transaction?wait_for=%s' % wait_for, service='transact', headers={'Content-Type': 'application/octet-stream'}, data=packed) as result:
            return push_reply_trace(result)
    def push_action(self, sender, service, method, data, keys=[]):
        '''
        Push a transaction consisting of a single action to the chain and return the transaction trace

        Raise TransactionError if the transaction fails
        '''
        return self.push_transaction(Transaction(self.get_tapos(), actions=[Action(sender, service, method, data)], claims=[]), keys=keys)

    # Transactions for key system services
    def prove_candidate_key(self, account, claim, provers=None):
        '''
        The proof that `account` holds the key of `claim`, as hex, from the
        first node that holds the key (POST /native/admin/keys/prove: this
        node, the nodes of `provers`, the other nodes of this node's
        cluster). None if no node that answers holds it.
        '''
        nodes = [self] + list(provers or [])
        cluster = getattr(self, 'cluster', None)
        if cluster is not None:
            nodes += list(cluster.nodes.values())
        for node in nodes:
            try:
                with node.post('/native/admin/keys/prove', service='x-admin', json={'account': account, 'claim': claim}) as reply:
                    if reply.status_code == 200:
                        return reply.json()['proof']
            except Exception:
                # (a node that is not running)
                pass
        return None

    def register_candidates(self, producers, provers=None, creator='accounts', keys=[], in_force=()):
        '''
        What the Producers service asks of an account before the
        producers can take it into a set: it is a registered candidate
        (regCandidate), and a key it has is registered with the proof
        that it holds it. For each producer of `producers` (the json
        form): its account is made if there is none (auth-any; by the
        accounts service's own account, which may make a name of any
        length: the tests' producers have names of one letter; `keys`
        sign that transaction: once the producers have keys, that
        account's actions need them). One with a key: a node that holds
        the key proves it and the account registers with the key and
        the proof; a producer whose key no node holds is left as it is,
        and the service refuses a set that names it. One with no key
        registers with none, unless it is one of `in_force` (the
        producers in force, who keep their seats without registering).

        A key is given as the node's call for its keys answers it
        (`auth`: the word of its type and its bytes). The claim is formed
        here, with the hash of the code that type's checker account holds
        on this chain (producer_claim).
        '''
        claims = self._producer_claims(producers)
        for p in producers:
            name = p['name']
            if not p['auth'].get('service'):
                # A producer with no key is an account too (auth-any): a
                # producer whose name is no account's has no vote, so a
                # set of such names could not be changed again.
                self.push_action(creator, 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 0}, keys=keys)
                if name not in in_force:
                    self.push_action(name, 'producers', 'regCandidate', {'endpoint': '', 'claim': dict(NO_CODE_CLAIM), 'proof': ''})
                continue
            claim = claims[name]
            proof = self.prove_candidate_key(name, claim, provers)
            if proof is None:
                continue
            self.push_action(creator, 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 0}, keys=keys)
            self.push_action(name, 'producers', 'regCandidate', {'endpoint': '', 'claim': claim, 'proof': proof})

    def _producer_claims(self, producers):
        '''The claim of each producer of `producers` that has a key, by the
        producer's name (producer_claim), formed with the list of checkers
        this node answers now. The list is asked for once, and only where
        a producer has a key.'''
        keyed = [p for p in producers if p['auth'].get('service')]
        if not keyed:
            return {}
        checkers = self.checkers()
        return {p['name']: producer_claim(checkers, p['auth']) for p in keyed}

    def producers_change_ended(self, token=None, timeout=120):
        '''
        Waits until no change of the producers is pending: the service
        takes one change of consensus at a time, and refuses the next
        while a set that was decided has not taken over.

        Raise TimeoutError if the timeout (seconds) expires first
        '''
        for i in range(timeout * 2):
            if self.producers_network(token)['pending'] is None:
                return
            time.sleep(0.5)
        raise TimeoutError('a change of the producers is still pending')

    def set_producers(self, prods, algorithm=None, provers=None, keys=[], token=None):
        '''
        Makes the block producers `prods`, by the producers' own acts
        (the service has no action that sets them from outside):

        - each account registers as a candidate, a key with the proof
          of the node that holds it (register_candidates; `provers`:
          more nodes to ask for the proof of a key);
        - a producer in force that is to have another key takes it
          itself (takeKey): alone, one producer at a time, each after
          the change before it has ended, and each at most once a day;
        - if the names, their order or the algorithm are to be other
          than those in force, the producers in force decide the set
          (propose): as many of them as the set in force needs say yes,
          each by proposing the same change, which is one decision.

        prods should be a list whose elements are any of
        - The name of a producer
        - A Node object
        - A json dict of the form {"name":<name>, "auth":<key>}, the key as
          the node's call for its keys answers it: the word of its type
          (the name of the type's checker account) and its bytes as hex
        algorithm should be either "cft" or "bft". If algorithm is None, the current consensus algorithm will be used.

        Every action is sent as the producer's own account, signed with
        `keys` (none for the open accounts of a test chain). `token`:
        as for get_producers. Returns the trace of the last transaction
        pushed, or None if there was nothing to change. The set the
        producers decided is pending when this returns.
        '''
        if algorithm not in (None, 'cft', 'bft'):
            raise ValueError('algorithm is "cft" or "bft"')
        producers = [_producer_and_key(p) for p in prods]
        network = self.producers_network(token)
        seats = {seat['account']: seat for seat in network['producers']}
        self.register_candidates(producers, provers=provers, keys=keys, in_force=seats)
        claims = self._producer_claims(producers)
        result = None
        for p in producers:
            seat = seats.get(p['name'])
            if seat is None or p['name'] not in claims:
                continue
            # A seat has the key already where it has these bytes under
            # this code: the whole hash is compared
            claim = claims[p['name']]
            if bytes(seat['keyVerifier']) == bytes.fromhex(claim['verifier']) and bytes(seat['key']) == bytes.fromhex(claim['rawData']):
                continue
            self.producers_change_ended(token)
            result = self.push_action(p['name'], 'producers', 'takeKey', {}, keys=keys)
        names = [p['name'] for p in producers]
        bft = network['bft'] if algorithm is None else algorithm == 'bft'
        if names != list(seats) or bft != network['bft']:
            self.producers_change_ended(token)
            change = {'Set': {'bft': bft, 'producers': names}}
            for voter in list(seats)[:network['needed']]:
                result = self.push_action(voter, 'producers', 'propose', {'change': change}, keys=keys)
        return result

    # Queries
    def graphql(self, service, query, token=None):
        '''
        Sends a GraphQL query to a service and returns the result as json

        Raise GraphQLError if the query fails
        '''
        headers = {}
        if token is not None:
            headers['Authorization'] = 'Bearer ' + token
        with self.post('/graphql', service=service, json={'query': query}, headers=headers) as result:
            result.raise_for_status()
            json = result.json()
            if 'errors' in json:
                raise GraphQLError(json)
            return json['data']

    # The two modes of replay protection (gofractally/psibase#2512).
    HASH_SIGN_AHEAD = 8        # seconds after the head block's time a hash-mode transaction expires
    DO_NOT_BROADCAST = 1
    SEQUENCED = 2
    # The last sequence this process signed for each account
    _last_sequence = {}

    def head_tapos(self):
        '''What a signer reads before it signs (GET /common/tapos/head, one
        packed record, all of one state): headNum, headTime (whole
        seconds), the block to name (refBlockIndex, refBlockNum and its
        whole id refBlockId, bytes), isFinal, and the pair a budget is
        counted in (claimGasLimit, claimGasSetup). An error if the node
        does not answer so (no block yet, or services that do not have
        it): nothing else is asked.

        The answer is remembered by its index: sign_transaction signs for
        the block a transaction's header was built from.'''
        no_head = "the node's /common/tapos/head does not give the head a signer reads"
        with  self.get('/common/tapos/head') as result:
            if result.status_code != 200:
                raise RuntimeError('%s (HTTP %d: %s)' % (no_head, result.status_code, result.text.strip()))
            try:
                head = psibase.unpack_signing_head(result.content)
            except ValueError as e:
                raise RuntimeError('%s (%s)' % (no_head, e))
        self.__dict__.setdefault('_signing_heads', {})[head['refBlockIndex']] = head
        return head

    def _head_named(self, tapos):
        '''The head a transaction's header was built from: the last answer
        of this node that named the block of its index. One is asked for if
        none is remembered (a header a script wrote itself).'''
        head = self.__dict__.get('_signing_heads', {}).get(tapos.refBlockIndex)
        if head is None:
            head = self.head_tapos()
        return head

    def _block_id_named(self, tapos):
        '''The whole id of the block a transaction names, for signedHash. A
        sign-in (do-not-broadcast) names no block: 32 zero bytes.'''
        if tapos.flags & API.DO_NOT_BROADCAST:
            return psibase.NO_BLOCK_ID
        head = self._head_named(tapos)
        if head['refBlockIndex'] != tapos.refBlockIndex:
            raise Exception('the transaction names the block of index %d, and this node last named index %d: its id is not known here' % (tapos.refBlockIndex, head['refBlockIndex']))
        return head['refBlockId']

    @staticmethod
    def _seconds(timestamp):
        '''A block's time as text, in whole seconds since the epoch (rounded down)'''
        if timestamp.endswith('Z'):
            timestamp = timestamp[:-1] + '+00:00'
        return int(datetime.datetime.fromisoformat(timestamp).timestamp())

    def head_time(self):
        '''The time of this node's head block, in whole seconds since the epoch (rounded down)'''
        return self.head_tapos()['headTime']

    def get_tapos(self, timeout=None, flags=0):
        '''Returns TaPoS for the current head block, in HASH mode: the
        transaction expires `timeout` seconds (8 unless given, and at most 8)
        after the time of this node's head block, not after this computer's
        clock; the chain takes none that expires more than 10 seconds after
        its block. Push it to this node, at once. For a transaction that has
        to live longer, see get_sequenced_tapos.

        With the do-not-broadcast flag (a login, which is not a chain
        transaction) the expiration is `timeout` seconds (10 unless given)
        after this computer's clock, as /login reads it.'''
        if flags & API.DO_NOT_BROADCAST:
            # (a sign-in names no block: index 0, and its keys sign the
            # hash with 32 zero bytes. The head is read for the pair.)
            self.head_tapos()
            index = 0
            expiration = time.time_ns() // 1000000000 + (10 if timeout is None else timeout)
        else:
            if timeout is None:
                timeout = API.HASH_SIGN_AHEAD
            if timeout > API.HASH_SIGN_AHEAD:
                raise ValueError('a transaction may expire at most %d seconds after the head block (asked: %d): use get_sequenced_tapos for one that lives longer' % (API.HASH_SIGN_AHEAD, timeout))
            head = self.head_tapos()
            index = head['refBlockIndex']
            expiration = head['headTime'] + timeout
        # (the budget is stated when the transaction is signed: 0 with no claim)
        return {'expiration': time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(expiration)), 'flags': flags,
                'refBlockIndex': index, 'claimBudget': 0}

    def get_sequenced_tapos(self, account, flags=0):
        '''Returns TaPoS for a SEQUENCED transaction whose first action
        `account` sends: valid for 120 blocks after this node's head. Its
        sequence is the head's time in seconds, or one above the last this
        process signed for the account, whichever is higher; it travels in
        the expiration field.'''
        head = self.head_tapos()
        sequence = max(head['headTime'], API._last_sequence.get(account, 0) + 1)
        API._last_sequence[account] = sequence
        return {'expiration': time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(sequence)), 'flags': flags | API.SEQUENCED,
                'refBlockIndex': head['refBlockIndex'], 'claimBudget': 0}

    def ask_producers(self, query, token=None):
        '''
        The answer of the producers' query service to `query` (GraphQL
        text to the service's `/graphql`, which `http` answers for a
        service that publishes a pql schema).

        The service answers only an account that is signed in. `token`
        is the login token of any account (services.Transact.login).
        Without one this signs in as the account that made the head
        block, which on a test chain is an open account (auth-any)
        whatever its block key, and keeps the token for the next call;
        a token that is refused is replaced once. A chain whose
        producers' accounts answer to keys needs `token`.
        '''
        if token is not None:
            return self.graphql('producers', query, token=token)
        kept = getattr(self, '_producers_reader', None)
        if kept is not None:
            try:
                return self.graphql('producers', query, token=kept)
            except (GraphQLError, requests.exceptions.HTTPError):
                self._producers_reader = None
        # (services imports this module: imported here, when it is used)
        from services import Transact
        self._producers_reader = Transact(self).login(self.get_block_header()['producer'])
        return self.graphql('producers', query, token=self._producers_reader)

    def get_producers(self, token=None):
        '''
        Returns a tuple of (current producers, next producers). The next producers are empty except when the chain is in the process of changing block producers.

        `token`: see ask_producers.
        '''
        network = self.ask_producers('{ network { producers { account } pending { producers { account } } } }', token)['network']
        seats = lambda consensus: [seat['account'] for seat in consensus['producers']]
        return (seats(network), seats(network['pending']) if network['pending'] else [])

    def producers_network(self, token=None):
        '''
        The set in force as the producers' query service answers it:
        `bft`, `needed` (how many yes a change needs), `producers` (in
        their order; each `account`, `keyVerifier` and `key`: the hash of
        the code that checks the key, 32 bytes, and the key's bytes, each
        as a list of numbers; 32 zero bytes and no bytes for no key) and
        `pending`
        (None, or `sinceBlock` of the set that was decided and has not
        taken over).

        `token`: see ask_producers.
        '''
        return self.ask_producers('{ network { bft needed producers { account keyVerifier key } pending { sinceBlock } } }', token)['network']

    def get_block_header(self, num=-1):
        '''Returns the header for a given blocknum. A negative num will return blocks from the end of the chain. -1 is the head block.'''
        if num == -1:
            args = 'last:1'
        else:
            if num < 0:
                num += self.get_block_header()['blockNum'] + 1
                if num < 0:
                    return None
            args = 'first:1 ge:%d' % num
        result = self.graphql('explorer', '''
            query {
                blocks(%s) {
                    edges {
                        node {
                            header {
                                blockNum
                                previous
                                time
                                producer
                                term
                                commitNum
                            }
                        }
                    }
                }
            }
        ''' % args)
        edges = result['blocks']['edges']
        if len(edges) == 0:
            return None
        else:
            return edges[0]['node']['header']

class Service(object):
    def __init__(self, api, service=None):
        self.api = api
        if service is not None:
            self.service = service

    def request(self, method, path, **kw):
        '''Makes an HTTP request and returns a Response. Other named parameters are passed through to requests.request.'''
        return self.api.request(method, path, self.service, **kw)
    def head(self, path, **kw):
        '''HTTP HEAD request'''
        return self.request('HEAD', path, **kw)
    def get(self, path, **kw):
        '''HTTP GET request'''
        return self.request('GET', path, **kw)
    def post(self, path, **kw):
        '''HTTP POST request'''
        return self.request('POST', path, **kw)
    def put(self, path, **kw):
        '''HTTP PUT request'''
        return self.request('PUT', path, **kw)
    def patch(self, path, **kw):
        '''HTTP PATCH request'''
        return self.request('PATCH', path, **kw)
    def delete(self, path, **kw):
        '''HTTP DELETE request'''
        return self.request('DELETE', path, **kw)

    def push_action(self, sender, method, data, keys=[]):
        '''
        Push a transaction consisting of a single action to the chain and return the transaction trace

        Raise TransactionError if the transaction fails
        '''
        return self.api.push_action(sender, self.service, method, data, keys)
    def graphql(self, query, token=None):
        '''
        Sends a GraphQL query to a service and returns the result as json

        Raise GraphQLError if the query fails
        '''
        return self.api.graphql(self.service, query, token)

_default_config = '''# psinode config
mount  = $PSIBASE_DATADIR/packages

http-timeout = 4
usage-flush-interval = 1
%s
[logger.stderr]
type   = console
filter = %s
format = %s
'''
_default_log_filter = 'Severity >= info'
_default_log_format = '[{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}'

def _write_config(dir, log_filter, log_format, softhsm, trustfile):
    logfile = os.path.join(dir, 'config')
    extra = ''
    if softhsm:
        extra += 'pkcs11-module = %s\n' % softhsm
    if trustfile:
        extra += 'tls-trustfile = %s\n' % trustfile
    if not os.path.exists(logfile):
        if log_filter is None:
            log_filter = _default_log_filter
        if log_format is None:
            log_format = _default_log_format
        with open(logfile, 'x') as f:
            f.write(_default_config % (extra, log_filter, log_format))

def _init_softhsm(dir, pin, module):
    conf = os.path.join(dir, 'softhsm.conf')
    tokens = os.path.join(dir, 'tokens')
    os.makedirs(tokens, exist_ok=True)
    with open(conf, 'w') as f:
        f.write('directories.tokendir = %s\n' % tokens)
    env = {'SOFTHSM2_CONF': conf}
    full_env = dict(os.environ)
    full_env.update(env)
    subprocess.run(['softhsm2-util', '--module', module, '--init-token', '--slot', '0', '--label', 'psibase', '--pin', pin, '--so-pin', pin], env=full_env, check=True)
    return env

_SKIP_RECORD_WAIT = {}
def _has_skip_record_wait(executable):
    '''Whether the node program has --skip-consensus-record-wait. Its name
    is looked for in the program file: a build without the option does
    not refuse it at once (x-admin does, when the node is up), and not
    every build lists it in --help.'''
    if executable not in _SKIP_RECORD_WAIT:
        found = False
        try:
            path = shutil.which(executable) or executable
            with open(path, 'rb') as f:
                found = b'skip-consensus-record-wait' in f.read()
        except Exception:
            pass
        _SKIP_RECORD_WAIT[executable] = found
    return _SKIP_RECORD_WAIT[executable]

# A node that listens on a TCP address does not start without an admin
# passkey or a one-time password to enrol one (x-admin; gofractally/psibase#2395).
# A node of a test that is given a TCP listener gets this password, unless
# the test sets the variable itself (None: the node is started without it).
# On such a node only the UNIX socket is an admin by itself, which is what
# every call of the harness goes over.
ADMIN_ENROLL_VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
ADMIN_ENROLL_PASSWORD = 'psinode-tests-one-time-password'
# A node does nothing but answer x-admin's host until its vault is unlocked
# (rust/node/psinode/VAULT.md, section 8). A test node is started with this
# option, which makes and unlocks its vault with no passkey; a test of the
# locked node sets insecure_test_mode = False on the node before it starts it.
INSECURE_TEST_MODE = '--insecure-test-mode'

def _is_tcp_listener(spec):
    spec = str(spec)
    return spec.startswith('http://') or spec.startswith('https://') or '/' not in spec

class Node(API):
    def __init__(self, executable='psinode', dir=None, hostname=None, producer=None, p2p=True, listen=[], log_filter=None, log_format=None, database_cache_policy=None, start=True, softhsm=None, trustfile=None, env={}, extra_args=[], new_producer=True, started_producers=None):
        '''
        Create a new psinode server
        If dir is not specified, the server will reside in a temporary directory

        new_producer: a producer that has no consensus record on its chain
        signs nothing for 5 to 10 minutes after it starts, unless it boots
        the chain itself (libraries/net: blocknet.hpp, "the wait"). A node
        of a test is made in an empty directory under a name that the test
        has just invented, for a chain that the test boots: its producer
        has signed nothing before, and the test knows that. So a start of
        such a node is given --skip-consensus-record-wait, as an operator
        who knew the same would give it.

        Whether a start is such a start is decided when the node is
        started, from what is there then, and all of this must hold:
        - the node has a producer name, and new_producer is true;
        - its directory has neither a database nor a consensus record (a
          node that was made with start=False and given a database
          afterwards, by load-snapshot or by a tool, is not in an empty
          directory when it starts);
        - no node has been started under that name before: not this Node
          object, and no other node of its cluster (started_producers,
          which Cluster.make_node passes). A new Node object on a new
          directory under a name that was used is what a lost disk looks
          like, and a test of one written the natural way must get the
          wait, not the override.
        Every other start finds the record an earlier one made, or waits.

        A test that knows more says so for one start:
        start(skip_record_wait=True) (the name is new although its
        directory is not empty: a database that was just loaded from a
        snapshot for a producer that never ran), or
        start(skip_record_wait=False). new_producer=False turns the
        automatic override off for the node altogether (a test of the wait
        itself, a directory that stands for a lost disk). (An executable
        that does not have the option, an older build that keeps no
        record, is never given it.)
        '''
        if dir is None:
            self.tempdir = tempfile.TemporaryDirectory()
            self.dir = self.tempdir.name
        else:
            self.dir = dir
        self.executable = executable
        self.hostname = hostname
        self.producer = producer
        self.socketpath = os.path.join(self.dir, 'socket')
        self.logpath = os.path.join(self.dir, 'psinode.log')
        self.env = dict(env)
        session = requests.Session()
        session.mount('http://', _LocalAdapter(self.socketpath))
        super().__init__('http://%s/' % hostname, session)
        os.makedirs(self.dir, exist_ok=True)
        if softhsm is not None:
            self.softhsm_pin = 'Ch4ng#Me!'
            self.env.update(_init_softhsm(os.path.join(self.dir, 'softhsm'), self.softhsm_pin, softhsm))
        _write_config(self.dir, log_filter, log_format, softhsm, trustfile)
        if isinstance(listen, str):
            listen = [listen]
        self.listen = listen
        self.p2p = p2p
        self.extra_args = list(extra_args)
        self.insecure_test_mode = True
        self.new_producer = new_producer
        # (a node outside a cluster knows of its own starts only)
        self.started_producers = started_producers if started_producers is not None else set()
        if start:
            self.start(database_cache_policy=database_cache_policy)
    def node_args(self):
        return ['-a', self.url, '--proxy', 'unix:' + self.socketpath]
    def first_start_of_new_producer(self):
        '''Whether a start now is the first start of a producer that has
        signed nothing before, as far as the harness can know: see
        __init__, new_producer. Looked at when the node is started.'''
        return (self.new_producer and self.producer is not None
                and self.producer not in self.started_producers
                and not os.path.exists(os.path.join(self.dir, 'state'))
                and not os.path.exists(os.path.join(self.dir, 'consensus-record')))
    def start(self, database_cache_policy=None, skip_record_wait=None):
        '''
        Starts the server.

        skip_record_wait: whether this start is given
        --skip-consensus-record-wait. None: only the first start of a new
        producer in an empty directory is (see __init__, new_producer).
        True: the test knows that this producer has signed nothing that is
        still undecided, and says so for this start.
        '''
        args = [self.executable, self.dir, "-l", self.socketpath]
        for interface in self.listen:
            args.extend(['-l', interface])
        if self.producer is not None:
            args.extend(['-p', self.producer])
        if self.hostname is not None:
            args.extend(['--host', self.hostname])
        args.extend(['--host', 'psibase.localhost'])
        if self.p2p:
            args.append('--p2p')
        if database_cache_policy is not None:
            args.extend(['--database-cache-policy', str(database_cache_policy)])
        args.extend(self.extra_args)
        if self.insecure_test_mode and INSECURE_TEST_MODE not in args:
            args.append(INSECURE_TEST_MODE)
        if skip_record_wait is None:
            skip_record_wait = self.first_start_of_new_producer()
        if skip_record_wait and '--skip-consensus-record-wait' not in args and _has_skip_record_wait(self.executable):
            args.append('--skip-consensus-record-wait')
        # What this start was given (a test can look)
        self.skipped_record_wait = '--skip-consensus-record-wait' in args
        if self.producer is not None:
            self.started_producers.add(self.producer)
        env = dict(os.environ)
        # Only enable development login when the test explicitly requests it.
        env.pop('PSIBASE_DEV_ADMIN_PASSWORD', None)
        # Each test node has a new database directory, and with it a new, empty
        # cache of compiled services. Share the user's cache so a service is
        # compiled once, not once per node per test.
        cache_home = env.get('XDG_CACHE_HOME') or os.path.join(os.path.expanduser('~'), '.cache')
        env.setdefault('PSIBASE_NATIVE_AOT_CACHE', os.path.join(cache_home, 'psibase', 'native-aot'))
        # (A node that is not a test node does not start without a passkey
        # or this password, whatever it listens on.)
        if not self.insecure_test_mode or any(_is_tcp_listener(interface) for interface in self.listen):
            env[ADMIN_ENROLL_VARIABLE] = ADMIN_ENROLL_PASSWORD
        for (k, v) in self.env.items():
            if v is None:
                env.pop(k, None)
            else:
                env[k] = v
        kw = {'env': env}
        with open(self.logpath, 'a') as logfile:
            self.child = subprocess.Popen(args, stderr=logfile, **kw)
        self._wait_for_startup()

    def new_api(self):
        '''
        Creates an independent API object
        '''
        session = requests.Session()
        session.mount('http://', _LocalAdapter(self.socketpath))
        return API(self.url, session)

    def __enter__(self):
        return self
    def __exit__(self, exc_type, exc_value, traceback):
        self.close()
    def __del__(self):
        self.close()
    # A node that is told to stop, by the admin service or by a signal,
    # gives itself ten seconds and then stops whatever it still waits for;
    # closing its database comes after that. It is killed only when it has
    # had that time and some more: at ten seconds sharp a node that needed
    # its limit would be killed while it was ending by itself.
    STOP_WAIT = 15
    def close(self):
        '''
        Stops the server and cleans up all associated resources.

        If a temporary directory was created for the node, it will be deleted.
        '''
        if hasattr(self, 'child'):
            # (SIGTERM: a clean stop, as the admin service's shutdown)
            self.child.terminate()
            try:
                self.child.wait(timeout=self.STOP_WAIT)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()

        if hasattr(self, 'tempdir'):
            self.tempdir.cleanup()
    def shutdown(self, force=False):
        '''Stop the server and wait for the server process to exit'''
        # A node that is not a test node takes nobody for an admin without
        # a session, its socket included, and so is not stopped by a
        # request: it is stopped as an operator stops it, by a signal. So
        # is any node that refuses the request.
        asked = False
        if self.insecure_test_mode:
            try:
                with self.post('/shutdown', service='x-admin', json={"force":force}) as reply:
                    asked = reply.status_code == requests.codes.ok
            except requests.exceptions.ConnectionError:
                pass
        self.session.close()
        if not asked and self.child.poll() is None:
            self.child.terminate()
        try:
            self.child.wait(timeout=self.STOP_WAIT)
        except:
            self.child.kill()
            self.child.wait()
        del self.child
    def wait(self, cond, timeout=10):
        '''
        Wait until cond(self) is true.

        Raise TimeoutError if the timeout expires first
        '''
        for i in range(timeout):
            try:
                if cond(self):
                    return
            except:
                pass
            time.sleep(1)
        if not cond(self):
            raise TimeoutError()
    def connect(self, other):
        '''Connect to a peer. other can be a URL or a Node object'''
        if isinstance(other, Node):
            url = other.socketpath
        else:
            url = other
        with self.post('/connect', service='x-peers', json={'url':url}) as result:
            result.raise_for_status()
    def disconnect(self, other):
        '''Disconnects a peer. other can be a peer id, a URL, or a Node object.'''
        if isinstance(other, int):
            result = self.post('/disconnect', service='x-peers', json={'id': other})
            result.raise_for_status()
            return True
        elif isinstance(other, str):
            with self.get('/peers', service='x-peers') as peers:
                peers.raise_for_status()
                for peer in peers.json():
                    if other in peer['urls']:
                        return self.disconnect(int(peer['socket']))
            return False
        else:
            return self.disconnect(other.socketpath) or other.disconnect(self.socketpath)
    def boot(self, producer=None, packages=[]):
        '''boots the chain. If a producer is not specified, uses the name of this node'''
        if producer is None:
            producer = self.producer
        if producer is None:
            raise RuntimeError("Producer required for boot")
        self.run_psibase(['boot'] + self.node_args() + ['-p', producer] + packages)
        now = datetime.datetime.now(datetime.timezone.utc)
        def isbooted(node):
            try:
                timestamp = node.get_block_header()['time']
            except requests.exceptions.HTTPError as e:
                return False
            if timestamp.endswith('Z'):
                timestamp = timestamp[:-1] + '+00:00'
            if datetime.datetime.fromisoformat(timestamp) <= now:
                return False
            return node.get_producers() == ([producer],[])
        self.wait(isbooted)
        if 'TestUsers' in packages:
            self.fund_test_users()
    def fund_test_users(self, amount=1000000000):
        '''
        Gives the TestUsers package's accounts something to move: alice
        creates a token (the chain's first, number 1, on a chain booted
        without the Genesis package), bob accepts it and takes payments of
        it at once, and each ends with `amount` of it.
        '''
        own = lambda account: {"trustee": account, "beneficiary": account, "kind": 0, "tag": "0"}
        # One transaction: each action needs what the one before it did.
        actions = [Action(sender, 'tokens', method, data) for sender, method, data in [
            ('alice', 'create', {"precision": 4, "max_issued": {"value": 1000000000000000}}),
            ('alice', 'mint', {"token_id": 1, "amount": {"value": 2 * amount}, "memo": ""}),
            ('alice', 'setState', {"token_id": 1, "state": 1}),
            ('bob', 'accept', {"token_id": 1}),
            ('bob', 'setState', {"token_id": 1, "state": 1}),
            ('alice', 'transfer', {"token_id": 1, "from": own('alice'), "to": own('bob'), "amount": {"value": amount},
                                   "memo": "", "data": "", "flags": 0, "terms": 0}),
        ]]
        self.push_transaction(Transaction(self.get_tapos(), actions=actions, claims=[]))
        # In a block before the test goes on.
        funded = datetime.datetime.now(datetime.timezone.utc)
        def in_a_block(node):
            timestamp = node.get_block_header()['time']
            if timestamp.endswith('Z'):
                timestamp = timestamp[:-1] + '+00:00'
            return datetime.datetime.fromisoformat(timestamp) > funded
        self.wait(in_a_block)
    def install(self, packages=[], sources=[]):
        '''installs a package'''
        self.run_psibase(['install', '-y'] + self.node_args() + ['--package-source=' + s for s in sources] + packages)
    def install_local(self, packages=[], sources=[]):
        '''installs a local package'''
        self.run_psibase(['install', '--local', '-y'] + self.node_args() + ['--package-source=' + s for s in sources] + packages)
    def run_psibase(self, args, *, check=True, **kw):
        self._find_psibase()
        result = subprocess.run([self.psibase] + args, check=check, timeout=100, **kw)
        return result
    def unlock_softhsm(self):
        with self.get('/native/admin/keys/devices', service='x-admin') as reply:
            reply.raise_for_status()
            for device in reply.json():
                print(device)
                if device["name"] == "psibase":
                    device_id = device["id"]
                    break
        with self.post('/native/admin/keys/unlock', service='x-admin', json={"device": device_id, "pin": self.softhsm_pin}) as reply:
            reply.raise_for_status()
        return device_id
    def log(self):
        return open(self.logpath, 'r')
    def print_log(self):
        try:
            with self.log() as f:
                for line in f.readlines():
                    print(line, end='')
        except FileNotFoundError:
            pass
    def _find_psibase(self):
        if not hasattr(self, 'psibase'):
            dirname = os.path.dirname(self.executable)
            if dirname == '':
                self.psibase = 'psibase'
            elif os.path.exists(os.path.join(dirname, 'psibase')):
                self.psibase = os.path.join(dirname, 'psibase')
            elif os.path.exists(os.path.join(dirname, 'rust', 'release', 'psibase')):
                self.psibase = os.path.join(dirname, 'rust', 'release', 'psibase')
            else:
                self.psibase = 'psibase'
    # How long a node is given to answer after it is started. (A wait
    # with no end leaves a test hung and its nodes running.)
    START_WAIT = 300
    def _wait_for_startup(self):
        deadline = time.monotonic() + self.START_WAIT
        while not self._is_ready():
            if time.monotonic() > deadline:
                self.child.kill()
                self.child.wait()
                self.print_log()
                raise Exception("psinode did not answer in %d s after it was started" % self.START_WAIT)
            time.sleep(0.1)
    def _is_ready(self):
        if self.child.poll() is not None:
            self.print_log()
            raise Exception("Failed to start psinode")
        try:
            with self.get('/native/admin/status', service='x-admin') as result:
                # A node that is not a test node takes nobody for an admin
                # without a session, its socket included: that it answers
                # at all, and refuses, is that it is up.
                if not self.insecure_test_mode and result.status_code == 401:
                    return True
                return result.status_code == requests.codes.ok and 'startup' not in result.json()
        except requests.exceptions.ConnectionError as e:
            return False
