use crate::AccountNumber;
/// The body of `POST x-http/register_server`: both members are required.
#[derive(psio::JsonText, psio::Serde)]
pub struct RegisterServerRequest {
    pub service: AccountNumber,
    pub server: AccountNumber,
}

#[crate::service(name = "x-http", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, HttpReply, HttpRequest, MethodNumber, SocketEndpoint, TLSInfo};

    /// Sends a message to a socket. HTTP sockets should use sendReply, instead.
    #[action]
    fn send(socket: i32, data: Vec<u8>, flags: u32) {
        unimplemented!()
    }

    /// Sends an HTTP request and returns the new socket.
    ///
    /// Must be followed by `setCallback(socket, callback, err)`, or the
    /// socket will be closed when the current context exits. When the response
    /// is available, it will be passed to `sender::callback(socket, reply)`.
    /// If the the request fails without a response, calls `sender::err(socket)`
    #[action]
    fn sendRequest(
        request: HttpRequest,
        tls: Option<TLSInfo>,
        endpoint: Option<SocketEndpoint>,
    ) -> i32 {
        unimplemented!()
    }

    /// Opens a websocket connection and returns the new socket.
    ///
    /// Must be followed by `setCallback(socket, callback, err)`, or the
    /// socket will be closed when the current context exits. The
    /// request method must be GET. The required headers for the websocket
    /// handshake will be added to the request if they are not already
    /// provided. If the connection is successfully established, calls
    /// `sender::callback(socket, reply)`. If the request fails without
    /// a response, calls `sender::err(socket, nullopt)`. If the response
    /// does not complete a websocket handshake, calls
    /// `sender::err(socket, optional(reply))`
    #[action]
    fn websocket(
        request: HttpRequest,
        tls: Option<TLSInfo>,
        endpoint: Option<SocketEndpoint>,
    ) -> i32 {
        unimplemented!();
    }

    /// Enables or disables automatic closing of the socket
    /// when the transaction context exits.
    ///
    /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
    #[action]
    fn autoClose(socket: i32, value: bool) {
        unimplemented!()
    }

    /// Allow another service to send a response to a socket
    ///
    /// Auto-close must be enabled and the current owner of the
    /// socket must be the sender. If local is false, then the
    /// reply is expected to come through http-server.
    #[action]
    fn giveSocket(socket: i32, service: AccountNumber, local: bool) {
        unimplemented!()
    }

    /// Take back ownership of a socket
    ///
    /// autoClose must not have been disabled after the sender called
    /// `giveSocket`. local must be true if it was true for the corresponding
    /// call to `giveSocket`.
    ///
    /// Returns true if taking ownership was successful
    #[action]
    fn takeSocket(socket: i32, local: bool) -> bool {
        unimplemented!()
    }

    /// Sends an HTTP response. The socket must have autoClose enabled.
    #[action]
    fn sendReply(socket: i32, response: HttpReply) {
        unimplemented!()
    }

    /// Accepts a websocket connection. The response must be a
    /// valid websocket handshake for the request.
    ///
    /// Must be followed by `setCallback(socket, callback, err)`, or the
    /// socket will be closed when the current context exits.
    #[action]
    fn accept(socket: i32, reply: HttpReply) {
        unimplemented!()
    }

    /// Changes the callback for a socket. The sender must be the owner
    /// of the socket.
    #[action]
    fn setCallback(socket: i32, callback: MethodNumber, err: MethodNumber) {
        unimplemented!()
    }

    /// Close a socket. The socket should be either a websocket
    /// or a pending http request. The regular close notification
    /// will be called.
    #[action]
    fn asyncClose(socket: i32) {
        unimplemented!()
    }

    /// Writes a message to the server log
    #[action]
    fn log(severity: u32, msg: String) {
        unimplemented!()
    }

    /// Returns the root host for a given host
    #[action]
    fn rootHost(host: String) -> psio::pssz::RawString {
        unimplemented!()
    }

    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        unimplemented!()
    }

    /// The reply `request` would get from the chain, for a request that
    /// arrived as a message on the events socket. Called by x-events.
    #[action]
    fn query(request: HttpRequest) -> Option<HttpReply> {
        unimplemented!()
    }

    /// Whether the rule between two apps' hosts refuses the page that
    /// `request` names in its `Origin` the host of `target`, and with
    /// what: the chain's HTTP service's answer. Called by x-events.
    #[action]
    fn hostsRefusal(request: HttpRequest, target: AccountNumber) -> Option<HttpReply> {
        unimplemented!()
    }

    /// Whether this node answers only requests it can bill to somebody.
    /// Called by x-events.
    #[action]
    fn identityRequired() -> bool {
        unimplemented!()
    }

    /// Called by the host at the beginning of a session
    #[action]
    fn startSession() {
        unimplemented!()
    }

    /// Returns true if the socket is over a secure connection (e.g. https)
    /// The sender must be the current owner of the socket.
    #[action]
    fn isSecure(socket: i32) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
