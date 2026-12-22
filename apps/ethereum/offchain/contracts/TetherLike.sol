// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// A TEST COIN for the wallet's tests and walk (offchain/devnode) that
/// BEHAVES AS TETHER DOES where Tether departs from the standard: 6
/// decimals, and `transfer`, `transferFrom` and `approve` ANSWER NOTHING
/// (the standard has each answer `true`); an allowance is changed only from
/// or to zero. It also SAYS OF ITSELF what Tether says ("Tether USD",
/// "USDT"): a contract may call itself anything, which is why a wallet shows
/// that in quotes beside the contract's address and never as a name.
/// Whoever creates it holds the whole supply. It is deployed on the
/// development node only, never on a real network; it is not Tether.
contract TetherLike {
    string public constant name = "Tether USD";
    string public constant symbol = "USDT";
    uint8 public constant decimals = 6;
    uint256 public totalSupply;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);
    constructor(uint256 supply) {
        totalSupply = supply;
        balanceOf[msg.sender] = supply;
        emit Transfer(address(0), msg.sender, supply);
    }
    function transfer(address to, uint256 value) external {
        _move(msg.sender, to, value);
    }
    function approve(address spender, uint256 value) external {
        require(value == 0 || allowance[msg.sender][spender] == 0, "allowance not zero");
        allowance[msg.sender][spender] = value;
        emit Approval(msg.sender, spender, value);
    }
    function transferFrom(address from, address to, uint256 value) external {
        uint256 allowed = allowance[from][msg.sender];
        require(allowed >= value, "allowance");
        if (allowed != type(uint256).max) allowance[from][msg.sender] = allowed - value;
        _move(from, to, value);
    }
    function _move(address from, address to, uint256 value) private {
        require(to != address(0), "to nobody");
        require(balanceOf[from] >= value, "balance");
        unchecked {
            balanceOf[from] -= value;
        }
        balanceOf[to] += value;
        emit Transfer(from, to, value);
    }
}
