// Standalone semantic model. No SDK calls or persistent state.
#include <cstdint>
#include <iostream>
#include <limits>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>

using U = std::uint64_t;
using Wide = unsigned __int128;
std::string hexn(Wide value, int digits) {
    std::string s(digits, '0');
    while (digits--) {
        s[digits] = "0123456789abcdef"[value & 15];
        value >>= 4;
    }
    return s;
}
std::string label(U id, bool mode, std::string name) {
    const U parent = id & ~U(255);
    if (!parent || !(id & 255)) return "error expected subaccount";
    if (name == "~") return hexn(0, 32) + " " + hexn(mode ? 2 : 0,2) + " ~ ~";
    constexpr std::string_view alphabet = "-0123456789abcdefghijklmnopqrstuvwxyz";
    if (name.size() > 24 || name.front() == '-' || name.back() == '-' ||
        name.find("--") != std::string::npos) return "error invalid subaccount label";
    Wide x = 0;
    for (auto c: name) {
        auto i = alphabet.find(c);
        if (i == std::string_view::npos) return "error invalid subaccount label";
        x = x * 38 + (i + 1);
    }
    for (size_t n = name.size(); n < 24; ++n) x *= 38;
    return hexn(x, 32) + " " + hexn(mode ? 2 : 0,2) + " 0b1f639e7d000000000400" +
           hexn(parent,16) + hexn(x,32) + " " + hexn(id & 255, 2);
}
std::string transition(U seq, bool mode, const std::string& event) {
    bool change = false;
    if (event == "install" || event == "replace" || event == "remove" ||
        event == "assign" || event == "stagedChange") {
        mode = false;
        change = true;
    } else if (event == "enable" || event == "disable") {
        bool next = event == "enable";
        change = mode != next;
        mode = next;
    } else if (event == "signout" || event == "authInc") change = true;
    else if (event != "freeze" && event != "restore" && event != "rename" && event != "same" && event != "upstream" &&
             event != "otherInc" && event != "stage" && event != "hold" &&
             event != "stagedSame" && event != "rollback") throw std::invalid_argument(event);
    if (change && seq == std::numeric_limits<U>::max()) return "error auth sequence exhausted";
    return std::to_string(seq + change) + " " + std::to_string(mode) + " " + std::to_string(change);
}
std::string evaluate(std::istringstream& in) {
    std::string op, kind, data;
    in >> op;
    bool mode, live, allowed;
    U id, seq;
    if (op == "label") {
        in >> std::hex >> id >> mode >> data;
        return label(id, mode, data);
    }
    if (op == "move") {
        in >> seq >> mode >> kind;
        return transition(seq,mode,kind);
    }
    if (op == "dispatch") {
        in >> std::hex >> id >> kind >> mode >> live >> allowed;
        if (kind == "precheck" || kind == "login") return "no-dispatch";
        if (kind == "root" && mode && !live) return "error delegation unavailable";
        if (!allowed) return "deny";
        return hexn(kind == "root" && mode ? id & ~U(255) : id,16);
    }
    if (op == "state") {
        // Input and output state in decimal, identities in fixed-width hex.
        U service, flags;
        in >> std::hex >> service >> std::dec >> flags >> kind;
        if (flags > 3) return "error invalid account state";
        if (kind == "freeze") flags |= 1;
        else if (kind == "restore") flags &= ~U(1);
        else if (kind == "assign" || kind == "install") flags &= ~U(2);
        else if (kind != "read" && kind != "rename") throw std::invalid_argument(kind);
        const U decider = (flags & 1) ? 0x0b1f639e7d000000ULL : service;
        return std::to_string(flags) + " " + hexn(decider,16);
    }
    if (op == "grant") {
        U current, start, end, now;
        bool consumed, compatible;
        in >> seq >> current >> start >> end >> now >> consumed >> compatible;
        return (seq == current && now >= start && now < end && !consumed && compatible) ? "allow" : "deny";
    }
    throw std::invalid_argument(op);
}
int main() {
    for (std::string s; std::getline(std::cin, s);) {
        std::istringstream in(s);
        in.exceptions(std::ios::badbit | std::ios::failbit);
        std::cout << evaluate(in) << '\n';
    }
}
