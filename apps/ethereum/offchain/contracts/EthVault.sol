// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// Fixed 2-of-3 custody of ETH and of any ERC20 coin. Anyone may register a
/// coin, execute a signed batch or collect what a batch could not deliver.
/// No upgrades, owner sweep, arbitrary calls, gas reimbursement or key rotation.
///
/// A COIN is an ERC20 contract's address; ETH is the coin at address zero.
/// Amounts cross to the other network in UNITS: `unitOf[coin]` of the coin's
/// own smallest parts make one unit. ETH's unit is 10 gwei (8 places). An
/// ERC20's unit is fixed once, by `register`, from what the coin's contract
/// answers: at most 8 places, and fewer when its whole supply counted in
/// units would not leave room in 64 bits.
///
/// EACH COIN IS ON ITS OWN: its deposits and its payments are counted apart,
/// and batches can never pay out more units of a coin than were deposited of
/// it. A coin whose contract lies can inflate only itself.
///
/// A BATCH CANNOT BE STOPPED BY A COIN OR BY A RECEIVER. Each payment is sent
/// at once with a fixed allowance of gas; one that fails for any reason (the
/// receiver refuses, the coin refuses, blocks the receiver, runs out of its
/// allowance or answers nonsense) is KEPT for its receiver, who collects it
/// with `claimFor` when it can be delivered. Nothing a coin's contract or a
/// receiver does makes `execute` fail.
///
/// NOT SUPPORTED: a coin whose balances change without a transfer (a
/// rebasing coin). A coin that keeps a fee on transfer is credited what
/// arrived, and its receiver is paid less the coin's own fee.
contract EthVault {
    address private constant ETH = address(0);
    uint256 private constant ETH_UNIT = 10 gwei;
    /// The most a coin's supply, in units, may be when it is registered: a quarter of 64 bits.
    uint256 private constant ROOM = type(uint64).max / 4;
    /// The gas one payment's send is given. A send that needs more is kept for `claimFor`, which has no such limit.
    uint256 private constant SEND_GAS = 150_000;
    /// What `execute` must still have after a send: the keeping of a failed payment and its own end.
    uint256 private constant AFTER_SEND_GAS = 80_000;

    address[3] public signers;
    bytes32 public deployment;
    uint256 public nextBatch;
    uint256 public nextDeposit = 1;
    /// The coin's smallest parts in one unit; zero for a coin that is not registered.
    mapping(address => uint256) public unitOf;
    /// Units deposited and not yet paid out by a batch, by coin.
    mapping(address => uint256) public outstanding;
    /// By coin, then by receiver: what a batch could not deliver, in the coin's smallest parts.
    mapping(address => mapping(address => uint256)) public claimable;
    bool private entered;

    event Configured(bytes32 deployment, uint256 chainId, address signer0, address signer1, address signer2);
    event Registered(address coin, uint8 decimals, uint8 places, uint256 unit);
    event Deposit(uint64 id, uint64 recipient, address coin, uint64 amountUnits);
    event BatchExecuted(uint256 nonce, bytes32 paymentsHash);
    event Kept(address coin, address recipient, uint256 amount);
    event Claimed(address coin, address recipient, uint256 amount);

    modifier locked() { require(!entered, "reentrant"); entered = true; _; entered = false; }

    constructor(bytes32 identity, address[3] memory keys) {
        require(identity != bytes32(0), "identity");
        for (uint256 i = 0; i < 3; i++) {
            require(keys[i] != address(0), "zero signer");
            for (uint256 j = 0; j < i; j++) require(keys[i] != keys[j], "duplicate signer");
        }
        deployment = identity; signers = keys;
        unitOf[ETH] = ETH_UNIT;
        emit Configured(identity, block.chainid, keys[0], keys[1], keys[2]);
    }

    /// Fixes an ERC20 coin's unit, once and for good. Anyone may, but only by
    /// a transaction sent straight here from an account with no code: nothing
    /// ran before this call, so the supply read is not one inflated for the
    /// length of a transaction (a flash mint).
    function register(address coin) external locked {
        require(msg.sender == tx.origin && msg.sender.code.length == 0, "direct calls only");
        require(coin != ETH && coin != address(this) && coin.code.length != 0, "not a coin");
        require(unitOf[coin] == 0, "registered");
        // `decimals` is optional in ERC20: a coin that does not say has none.
        uint256 decimals = _read(coin, 0x313ce567, false);
        require(decimals <= 77, "decimals");
        uint256 supply = _read(coin, 0x18160ddd, false);
        uint256 places = decimals > 8 ? 8 : decimals;
        while (places > 0 && supply / 10 ** (decimals - places) > ROOM) places--;
        uint256 unit = 10 ** (decimals - places);
        unitOf[coin] = unit;
        emit Registered(coin, uint8(decimals), uint8(places), unit);
    }

    function deposit(uint64 recipient) external payable locked {
        require(msg.value % ETH_UNIT == 0, "deposit units");
        _deposit(ETH, recipient, msg.value / ETH_UNIT);
    }

    /// Takes `amount` of a registered coin from the sender, who allowed it
    /// first, and credits the units that ARRIVED: a coin may keep a fee. What
    /// is left over below one unit stays here and is nobody's.
    function depositToken(address coin, uint256 amount, uint64 recipient) external locked {
        uint256 unit = unitOf[coin];
        require(coin != ETH && unit != 0, "not registered");
        uint256 before = _read(coin, 0x70a08231, true);
        _send(coin, abi.encodeWithSelector(0x23b872dd, msg.sender, address(this), amount));
        uint256 held = _read(coin, 0x70a08231, true);
        require(held >= before, "coin took funds");
        _deposit(coin, recipient, (held - before) / unit);
    }

    function _deposit(address coin, uint64 recipient, uint256 units) private {
        uint256 total = outstanding[coin] + units;
        require(recipient != 0 && units > 0 && total <= type(uint64).max, "deposit units");
        require(nextDeposit <= type(uint64).max, "deposit ids exhausted");
        outstanding[coin] = total;
        emit Deposit(uint64(nextDeposit++), recipient, coin, uint64(units));
    }

    function digest(uint256 nonce, bytes32 paymentsHash) public view returns (bytes32) {
        bytes32 domain = keccak256(abi.encode(
            keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract,bytes32 salt)"),
            keccak256("PsibaseETHBridge"), keccak256("2"), block.chainid, address(this), deployment));
        return keccak256(abi.encodePacked(hex"1901", domain, keccak256(abi.encode(keccak256("Batch(uint256 nonce,bytes32 paymentsHash)"), nonce, paymentsHash))));
    }

    /// A payment is (coin, receiver, units); `paymentsHash` is the keccak of
    /// the payments one after another, 20 + 20 + 8 bytes each. Every payment
    /// is sent here and now; one that cannot be delivered is kept (`Kept`).
    function execute(uint256 nonce, address[] calldata coins, address[] calldata recipients, uint64[] calldata amounts, bytes[] calldata signatures) external locked {
        require(nonce == nextBatch && recipients.length > 0 && recipients.length <= 32 && recipients.length == amounts.length && recipients.length == coins.length && signatures.length == 2, "batch shape");
        bytes32 paymentsHash = _paymentsHash(coins, recipients, amounts);
        _signedByTwo(digest(nonce, paymentsHash), signatures);
        nextBatch++;
        for (uint256 i = 0; i < recipients.length; i++) _pay(coins[i], recipients[i], amounts[i]);
        emit BatchExecuted(nonce, paymentsHash);
    }

    function _paymentsHash(address[] calldata coins, address[] calldata recipients, uint64[] calldata amounts) private view returns (bytes32) {
        bytes memory packed;
        for (uint256 i = 0; i < recipients.length; i++) {
            require(recipients[i] != address(0) && recipients[i] != address(this) && amounts[i] > 0, "payment");
            packed = bytes.concat(packed, bytes20(coins[i]), bytes20(recipients[i]), bytes8(amounts[i]));
        }
        return keccak256(packed);
    }

    function _signedByTwo(bytes32 message, bytes[] calldata signatures) private view {
        address previous;
        for (uint256 i = 0; i < 2; i++) {
            bytes calldata signature = signatures[i]; require(signature.length == 65, "signature size");
            bytes32 r; bytes32 s; uint8 v;
            assembly { r := calldataload(signature.offset) s := calldataload(add(signature.offset, 32)) v := byte(0, calldataload(add(signature.offset, 64))) }
            require(uint256(s) <= 0x7fffffffffffffffffffffffffffffff5d576e7357a4501ddfe92f46681b20a0 && (v == 27 || v == 28), "signature canonicality");
            address signer = ecrecover(message, v, r, s); require(signer > previous && (signer == signers[0] || signer == signers[1] || signer == signers[2]), "signature authority"); previous = signer;
        }
    }

    /// One payment of a batch. The only things that make it fail are the
    /// batch's own: a coin that is not registered, more units than were
    /// deposited of the coin, or too little gas brought by whoever executes
    /// (so nobody makes a send fail by bringing too little). What the coin's
    /// contract or the receiver does decides only whether the payment is
    /// delivered or kept: the send has its own allowance of gas, and no more
    /// than one word of what it answers is ever read or copied.
    function _pay(address coin, address recipient, uint64 amount) private {
        uint256 unit = unitOf[coin];
        require(unit != 0, "not registered");
        // Never more of a coin than was deposited of it (checked arithmetic refuses).
        outstanding[coin] -= amount;
        uint256 value = uint256(amount) * unit;
        // (A call is given at most 63/64 of the gas that is left.)
        require(gasleft() >= SEND_GAS + SEND_GAS / 63 + AFTER_SEND_GAS, "gas");
        bool sent;
        uint256 allowance = SEND_GAS;
        if (coin == ETH) {
            assembly { sent := call(allowance, recipient, value, 0, 0, 0, 0) }
        } else {
            // `transfer(recipient, value)`. Tether and others answer nothing
            // where the standard answers true: both are taken; false, a
            // failure, anything else, or an address with no code are not.
            assembly {
                let at := mload(0x40)
                mstore(at, 0xa9059cbb00000000000000000000000000000000000000000000000000000000)
                mstore(add(at, 4), recipient)
                mstore(add(at, 36), value)
                mstore(0, 0)
                let ok := call(allowance, coin, 0, at, 68, 0, 32)
                let answered := returndatasize()
                sent := and(and(ok, gt(extcodesize(coin), 0)), or(iszero(answered), and(gt(answered, 31), eq(mload(0), 1))))
            }
        }
        if (!sent) {
            claimable[coin][recipient] += value;
            emit Kept(coin, recipient, value);
        }
    }

    /// Delivers what a batch kept. Funds always go to the signed recipient,
    /// regardless of who pays the gas; while they cannot be delivered this
    /// fails and they stay kept.
    function claimFor(address coin, address payable recipient) external locked {
        uint256 value = claimable[coin][recipient]; require(value > 0, "nothing kept");
        claimable[coin][recipient] = 0;
        if (coin == ETH) { (bool ok,) = recipient.call{value: value}(""); require(ok, "recipient rejected ETH"); }
        else _send(coin, abi.encodeWithSelector(0xa9059cbb, recipient, value));
        emit Claimed(coin, recipient, value);
    }

    /// One number read from a coin: `decimals()` 0x313ce567, `totalSupply()`
    /// 0x18160ddd, or `balanceOf(this)` 0x70a08231. A coin that does not
    /// answer is refused where `must`, and read as zero otherwise. (Never
    /// used by `execute`.)
    function _read(address coin, bytes4 selector, bool must) private view returns (uint256 value) {
        (bool ok, bytes memory out) = coin.staticcall(selector == 0x70a08231 ? abi.encodeWithSelector(selector, address(this)) : abi.encodeWithSelector(selector));
        if (ok && out.length >= 32) return abi.decode(out, (uint256));
        require(!must, "coin did not answer");
    }

    /// A transfer by the coin's contract, for a deposit or a claim: it works
    /// or the whole call fails. Tether and others answer nothing where the
    /// standard answers true: both are taken, false is not. (Never used by
    /// `execute`.)
    function _send(address coin, bytes memory call) private {
        require(coin.code.length != 0, "not a coin");
        (bool ok, bytes memory out) = coin.call(call);
        require(ok && (out.length == 0 || (out.length >= 32 && abi.decode(out, (uint256)) == 1)), "coin refused");
    }
}
