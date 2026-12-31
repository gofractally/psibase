// Compile with the PSIO headers pinned in the handoff.
// AccountNumber is represented by its exact u64 scalar on both binary paths.
#include <psio/pssz.hpp>
#include <psio/key.hpp>
#include <psio/compress_name.hpp>
#include <psio/reflect.hpp>
#include <psio/ext_int.hpp>
#include <iomanip>
#include <iostream>
#include <tuple>
#include <array>

using A = std::uint64_t;
struct Account { A accountNum, authService; std::uint64_t authSequence; std::uint32_t txSequence; psio::uint128 fullName; std::uint8_t state; };
PSIO_REFLECT(Account,accountNum,authService,authSequence,txSequence,fullName,state)
struct Label { A child; std::string label; };
PSIO_REFLECT(Label,child,label)
struct Lookup { A parent; std::string label; };
PSIO_REFLECT(Lookup,parent,label)
struct Notify { A account; };
PSIO_REFLECT(Notify,account)
struct Mode { A child; bool enabled; A expectedAuth; std::uint64_t expectedSeq; };
PSIO_REFLECT(Mode,child,enabled,expectedAuth,expectedSeq)
struct Pin { A service; std::array<std::uint8_t,32> codeHash; std::uint8_t vmType,vmVersion; };
PSIO_REFLECT(Pin,service,codeHash,vmType,vmVersion)
struct Capability { A child,parent; };
PSIO_REFLECT(Capability,child,parent)

void render(std::string_view name, const auto& data) {
    std::cout << name << ' ' << std::hex << std::setfill('0');
    if (name=="index" || name.substr(0,7)=="Account") std::cout << "----------------";
    else std::cout << std::setw(16) << psio::detail::method_to_number(name);
    std::cout << ' ';
    for (auto b : data) std::cout << std::setw(2) << static_cast<unsigned>(static_cast<std::uint8_t>(b));
    std::cout << '\n';
}
int main() {
    A parent = 0x5c5dc00000000000, child=parent+2;
    auto label = (psio::uint128{0x2cd2ecefb3ef385a}<<64) | 0xdf6fc9a8e5200000ULL;
    render("index",psio::to_key(std::tuple{A{0x0b1f639e7d000000},std::uint16_t{4},std::uint8_t{0},parent,label}));
    render("Account",psio::to_pssz(Account{child,child,2,0,label,0}));
    render("AccountAs",psio::to_pssz(Account{child,child,2,0,label,2}));
    render("AccountBoth",psio::to_pssz(Account{child,child,2,0,label,3}));
    render("setSubName",psio::to_pssz(Label{child,"pit"}));
    render("getSub",psio::to_pssz(Lookup{parent,"pit"}));
    render("codeChanged",psio::to_pssz(Notify{child}));
    render("setActAs",psio::to_pssz(Mode{child,true,child,2}));
    Pin p{child,{},0,1};
    p.codeHash.fill(0x11);
    render("setCodeByHash",psio::to_pssz(p));
    render("canActAsSys",psio::to_pssz(Capability{child,parent}));
}
