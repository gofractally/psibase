// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// A TEST CONTRACT: A COIN THAT MISBEHAVES ON PURPOSE, for the vault's tests
/// (offchain/fixtures/tests). It is never deployed on a real network, it is
/// worth nothing, and ANYBODY may change how it behaves (`setMode`,
/// `setReentry`, `setBlocked`): nothing about it is safe.
///
/// Whoever creates it holds the whole supply. It says the decimals it was
/// created with, or (created with `says` false) has no `decimals` at all: a
/// call of it fails, as with a coin that has no such function.
///
/// `mode` decides what `transfer` and `transferFrom` do:
///
///   0 HONEST    moves the amount, answers true
///   1 REVERTS   fails
///   2 BURNS     never ends: it uses all the gas it was given
///   3 FALSE     moves nothing, answers false
///   4 TWO       moves the amount, answers the number 2
///   5 SHORT     moves the amount, answers 31 bytes
///   6 BOMB      answers a megabyte of zeros with a one in front
///   7 SMALL     moves the amount, answers 64 KiB with a one in front
///   8 REENTERS  calls `target` with `reentry` first and says what came of
///               it (the event `Reentered`); then moves, answers true
///   9 NOTHING   moves nothing, answers true
///  10 FEE       moves the amount less a hundredth, which is gone; answers true
///  11 TAKES     `transferFrom` takes the amount from `from` and gives the
///               receiver nothing; `transfer` as HONEST
///  12 SHRINKS   `transferFrom` moves nothing and takes from the receiver
///               what it held, up to the amount; `transfer` as HONEST
///
/// In every mode a transfer to an address on the block list (`setBlocked`)
/// fails.
contract TestHostileCoin {
    uint8 public constant HONEST = 0;
    uint8 public constant REVERTS = 1;
    uint8 public constant BURNS = 2;
    uint8 public constant FALSE = 3;
    uint8 public constant TWO = 4;
    uint8 public constant SHORT = 5;
    uint8 public constant BOMB = 6;
    uint8 public constant SMALL = 7;
    uint8 public constant REENTERS = 8;
    uint8 public constant NOTHING = 9;
    uint8 public constant FEE = 10;
    uint8 public constant TAKES = 11;
    uint8 public constant SHRINKS = 12;

    string public constant name = "Hostile Test Coin";
    string public constant symbol = "HOSTILE";
    uint256 public totalSupply;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => bool) public blocked;
    uint8 public mode;
    /// What REENTERS calls, and with what.
    address public target;
    bytes public reentry;
    uint256 private burned;
    uint8 private immutable places;
    bool private immutable says;

    event Transfer(address indexed from, address indexed to, uint256 value);
    /// What REENTERS's call came to: whether it worked, and the keccak of
    /// what it answered (of a failure: of its revert data).
    event Reentered(bool worked, bytes32 answer);

    constructor(uint256 supply, uint8 decimals_, bool says_) {
        totalSupply = supply;
        balanceOf[msg.sender] = supply;
        places = decimals_;
        says = says_;
    }

    /// `decimals()` (0x313ce567), for a coin that says its decimals. Every
    /// other call that names no function here fails, and so does that one
    /// for a coin that does not say.
    fallback() external {
        if (msg.sig == 0x313ce567 && says) {
            uint256 answer = places;
            assembly {
                mstore(0, answer)
                return(0, 32)
            }
        }
        revert("no such function");
    }

    function setMode(uint8 mode_) external {
        mode = mode_;
    }

    function setReentry(address target_, bytes calldata reentry_) external {
        target = target_;
        reentry = reentry_;
    }

    function setBlocked(address who, bool on) external {
        blocked[who] = on;
    }

    function approve(address spender, uint256 value) external returns (bool) {
        allowance[msg.sender][spender] = value;
        return true;
    }

    function transfer(address to, uint256 value) external returns (bool) {
        return _act(msg.sender, to, value, false);
    }

    function transferFrom(address from, address to, uint256 value) external returns (bool) {
        uint256 allowed = allowance[from][msg.sender];
        require(allowed >= value, "allowance");
        allowance[from][msg.sender] = allowed - value;
        return _act(from, to, value, true);
    }

    function _act(address from, address to, uint256 value, bool pulled) private returns (bool) {
        require(!blocked[to], "blocked");
        uint8 how = mode;
        if (how == REVERTS) revert("hostile");
        if (how == BURNS) {
            while (true) burned++;
        }
        if (how == FALSE) return false;
        if (how == NOTHING) return true;
        if (how == BOMB) {
            assembly {
                mstore(0, 1)
                return(0, 1048576)
            }
        }
        if (how == REENTERS) {
            (bool ok, bytes memory answer) = target.call(reentry);
            emit Reentered(ok, keccak256(answer));
        }
        if (how == FEE) {
            uint256 fee = value / 100;
            _move(from, to, value - fee);
            _move(from, address(0xdead), fee);
            return true;
        }
        if (how == TAKES && pulled) {
            _move(from, address(0xdead), value);
            return true;
        }
        if (how == SHRINKS && pulled) {
            uint256 held = balanceOf[to];
            balanceOf[to] = held - (held < value ? held : value);
            return true;
        }
        _move(from, to, value);
        if (how == TWO) {
            assembly {
                mstore(0, 2)
                return(0, 32)
            }
        }
        if (how == SHORT) {
            assembly {
                mstore(0, 0x0101010101010101010101010101010101010101010101010101010101010101)
                return(0, 31)
            }
        }
        if (how == SMALL) {
            assembly {
                mstore(0, 1)
                return(0, 65536)
            }
        }
        return true;
    }

    function _move(address from, address to, uint256 value) private {
        require(balanceOf[from] >= value, "balance");
        unchecked {
            balanceOf[from] -= value;
        }
        balanceOf[to] += value;
        emit Transfer(from, to, value);
    }
}
