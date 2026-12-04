// The page's side of this program's passkeys (src/passkeys.rs): the web
// view refuses WebAuthn here, so `navigator.credentials.create` and `.get`
// for a public key are answered by this program. Only in a top-level page;
// a frame inside a page keeps what the web view gives it.
(function () {
  if (window.top !== window || !window.CredentialsContainer || !window.PublicKeyCredential || !window.ipc) return;
  var pending = {};
  var counter = 0;

  function b64(value) {
    var bytes = value instanceof ArrayBuffer ? new Uint8Array(value) : new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    var text = '';
    for (var i = 0; i < bytes.length; i++) text += String.fromCharCode(bytes[i]);
    return btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function bytes(text) {
    var raw = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
    var out = new Uint8Array(raw.length);
    for (var i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
    return out.buffer;
  }
  function maybe(value) { return value === undefined || value === null ? undefined : b64(value); }
  function nonce() {
    var random = new Uint8Array(16);
    crypto.getRandomValues(random);
    return (++counter) + '.' + b64(random);
  }
  function ask(op, payload) {
    return new Promise(function (resolve, reject) {
      var id = nonce();
      pending[id] = { resolve: resolve, reject: reject };
      window.ipc.postMessage(JSON.stringify({ psibrowser: 'webauthn', id: id, op: op, payload: payload }));
    });
  }
  Object.defineProperty(window, '__psibrowserWebauthn', {
    value: function (id, ok, value) {
      var waiting = pending[id];
      if (!waiting) return;
      delete pending[id];
      if (ok) waiting.resolve(value);
      else waiting.reject(new DOMException(value.message, value.name));
    }
  });

  function extensionsIn(extensions) {
    var out = {};
    if (!extensions) return out;
    if (extensions.prf) {
      out.prf = {};
      if (extensions.prf.eval) {
        out.prf.eval = { first: maybe(extensions.prf.eval.first) };
      }
    }
    if (extensions.largeBlob) {
      out.largeBlob = { support: extensions.largeBlob.support, read: extensions.largeBlob.read, write: maybe(extensions.largeBlob.write) };
    }
    return out;
  }
  function extensionsOut(extensions) {
    var out = {};
    if (extensions.prf) {
      out.prf = { enabled: extensions.prf.enabled };
      if (extensions.prf.results) out.prf.results = { first: bytes(extensions.prf.results.first) };
    }
    if (extensions.largeBlob) {
      out.largeBlob = {};
      if ('supported' in extensions.largeBlob) out.largeBlob.supported = extensions.largeBlob.supported;
      if ('written' in extensions.largeBlob) out.largeBlob.written = extensions.largeBlob.written;
      if (extensions.largeBlob.blob) out.largeBlob.blob = bytes(extensions.largeBlob.blob);
    }
    return out;
  }
  function own(prototype, values) {
    var made = Object.create(prototype);
    Object.keys(values).forEach(function (name) {
      Object.defineProperty(made, name, { value: values[name], enumerable: true });
    });
    return made;
  }
  function credential(answer, response) {
    var results = extensionsOut(answer.extensions || {});
    return own(PublicKeyCredential.prototype, {
      id: answer.id,
      rawId: bytes(answer.id),
      type: 'public-key',
      authenticatorAttachment: 'platform',
      response: response,
      getClientExtensionResults: function () { return results; }
    });
  }

  function create(options) {
    var pk = options.publicKey;
    return ask('create', {
      rp: { id: pk.rp && pk.rp.id, name: pk.rp && pk.rp.name },
      user: { id: maybe(pk.user && pk.user.id), name: pk.user && pk.user.name, displayName: pk.user && pk.user.displayName },
      challenge: maybe(pk.challenge),
      pubKeyCredParams: (pk.pubKeyCredParams || []).map(function (p) { return { type: p.type, alg: p.alg }; }),
      extensions: extensionsIn(pk.extensions)
    }).then(function (answer) {
      var publicKey = bytes(answer.publicKey);
      var authenticatorData = bytes(answer.authenticatorData);
      return credential(answer, own(AuthenticatorAttestationResponse.prototype, {
        clientDataJSON: bytes(answer.clientDataJSON),
        attestationObject: bytes(answer.attestationObject),
        getPublicKey: function () { return publicKey; },
        getPublicKeyAlgorithm: function () { return -7; },
        getAuthenticatorData: function () { return authenticatorData; },
        getTransports: function () { return ['internal']; }
      }));
    });
  }
  function get(options) {
    var pk = options.publicKey;
    // Offering passkeys in a form's autofill is not something this does.
    if (options.mediation === 'conditional') {
      return Promise.reject(new DOMException('Conditional mediation is not available.', 'NotAllowedError'));
    }
    return ask('get', {
      rpId: pk.rpId,
      challenge: maybe(pk.challenge),
      allowCredentials: (pk.allowCredentials || []).map(function (c) { return { type: c.type, id: maybe(c.id) }; }),
      extensions: extensionsIn(pk.extensions)
    }).then(function (answer) {
      return credential(answer, own(AuthenticatorAssertionResponse.prototype, {
        clientDataJSON: bytes(answer.clientDataJSON),
        authenticatorData: bytes(answer.authenticatorData),
        signature: bytes(answer.signature),
        userHandle: bytes(answer.userHandle)
      }));
    });
  }

  var platform = { create: CredentialsContainer.prototype.create, get: CredentialsContainer.prototype.get };
  function replace(name, ours) {
    Object.defineProperty(CredentialsContainer.prototype, name, {
      configurable: true,
      writable: true,
      value: function (options) {
        if (!options || !options.publicKey) return platform[name].apply(this, arguments);
        try { return ours(options); } catch (e) { return Promise.reject(e); }
      }
    });
  }
  replace('create', create);
  replace('get', get);

  function fixed(name, value) {
    Object.defineProperty(PublicKeyCredential, name, { configurable: true, writable: true, value: value });
  }
  fixed('isUserVerifyingPlatformAuthenticatorAvailable', function () { return Promise.resolve(true); });
  fixed('isConditionalMediationAvailable', function () { return Promise.resolve(false); });
  fixed('getClientCapabilities', function () {
    return Promise.resolve({
      conditionalCreate: false, conditionalGet: false, hybridTransport: false, immediateGet: false,
      passkeyPlatformAuthenticator: true, userVerifyingPlatformAuthenticator: true, relatedOrigins: false,
      signalAllAcceptedCredentials: false, signalCurrentUserDetails: true, signalUnknownCredential: true,
      'extension:prf': true, 'extension:largeBlob': true
    });
  });
  fixed('signalUnknownCredential', function (o) {
    return ask('forget', { rpId: o.rpId, credentialId: o.credentialId }).then(function () {});
  });
  fixed('signalCurrentUserDetails', function (o) {
    return ask('relabel', { rpId: o.rpId, userId: o.userId, name: o.name, displayName: o.displayName }).then(function () {});
  });
})();
