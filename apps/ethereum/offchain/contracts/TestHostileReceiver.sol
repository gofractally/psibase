// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// A TEST CONTRACT: A RECEIVER OF ETH THAT MISBEHAVES ON PURPOSE, and a
/// contract that calls another for whoever asks, for the vault's tests
/// (offchain/fixtures/tests). It is never deployed on a real network, and
/// ANYBODY may change how it behaves and have it call anything: nothing
/// about it is safe, and nothing of value is ever sent to it.
///
/// `mode` decides what it does when it is sent ETH:
///
///   0 ACCEPTS   takes it
///   1 REFUSES   fails
///   2 BURNS     never ends: it uses all the gas it was given
///   3 REENTERS  calls `target` with `reentry` first and says what came of
///               it (the event `Reentered`); then takes it
///   4 HEAVY     writes six words of storage (some 135,000 gas the first
///               time) and takes it: a receiver that needs nearly all the
///               gas a payment is given
///
/// Created with a target, it calls that target once WHILE IT IS BEING
/// CREATED (it has no code yet then) and keeps what came of it (`created`,
/// `createdAnswer`).
contract TestHostileReceiver {
    uint8 public constant ACCEPTS = 0;
    uint8 public constant REFUSES = 1;
    uint8 public constant BURNS = 2;
    uint8 public constant REENTERS = 3;
    uint8 public constant HEAVY = 4;

    uint8 public mode;
    address public target;
    bytes public reentry;
    bool public created;
    bytes32 public createdAnswer;
    uint256 private burned;
    uint256[6] private heavy;

    /// What REENTERS's call came to: whether it worked, and the keccak of
    /// what it answered (of a failure: of its revert data).
    event Reentered(bool worked, bytes32 answer);

    constructor(address target_, bytes memory call_) {
        if (target_ != address(0)) {
            (bool ok, bytes memory answer) = target_.call(call_);
            created = ok;
            createdAnswer = keccak256(answer);
        }
    }

    function setMode(uint8 mode_) external {
        mode = mode_;
    }

    function setReentry(address target_, bytes calldata reentry_) external {
        target = target_;
        reentry = reentry_;
    }

    /// Calls `to` with `data` (and the ETH sent along), as this contract;
    /// fails as that call fails, in its words.
    function forward(address to, bytes calldata data) external payable returns (bytes memory) {
        (bool ok, bytes memory answer) = to.call{value: msg.value}(data);
        if (!ok) {
            assembly {
                revert(add(answer, 32), mload(answer))
            }
        }
        return answer;
    }

    receive() external payable {
        uint8 how = mode;
        if (how == REFUSES) revert("refused");
        if (how == BURNS) {
            while (true) burned++;
        }
        if (how == REENTERS) {
            (bool ok, bytes memory answer) = target.call(reentry);
            emit Reentered(ok, keccak256(answer));
        }
        if (how == HEAVY) {
            for (uint256 i = 0; i < 6; i++) heavy[i] += 1;
        }
    }
}
