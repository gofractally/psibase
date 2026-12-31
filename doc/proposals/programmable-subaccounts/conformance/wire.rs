// Compile with the exact PSIO library pinned by both projects.
// Only AccountNumber's fixed wire scalar and the specified records are needed.
#![allow(non_snake_case)]
use psio::{PsszPack, to_pssz, to_key, compress_name::method_to_number};

#[derive(PsszPack)]
#[psio(definition_will_not_change)]
struct A {value:u64}
#[derive(PsszPack)]
struct Account {accountNum:A,authService:A,authSequence:u64,txSequence:u32,fullName:u128,state:u8}
#[derive(PsszPack)]
struct Label {child:A,label:String}
#[derive(PsszPack)]
struct Lookup {parent:A,label:String}
#[derive(PsszPack)]
struct Notify {account:A}
#[derive(PsszPack)]
struct Mode {child:A,enabled:bool,expectedAuth:A,expectedSeq:u64}
#[derive(PsszPack)]
struct Pin {service:A,codeHash:[u8;32],vmType:u8,vmVersion:u8}
#[derive(PsszPack)]
struct Capability {child:A,parent:A}
fn render(name:&str, bytes:Vec<u8>) {
    let code = match name {
        "index"|"Account"|"AccountAs"|"AccountBoth" => "----------------".to_string(),
        _=>format!("{:016x}",method_to_number(name)),
    };
    println!("{name} {code} {}",bytes.iter().map(|b|format!("{b:02x}")).collect::<String>());
}
fn main() {
    let p=|| A{value:0x5c5dc00000000000};
    let c=|| A{value:0x5c5dc00000000002};
    let label=0x2cd2ecefb3ef385adf6fc9a8e5200000u128;
    render("index",to_key(&(0x0b1f639e7d000000u64,4u16,0u8,p().value,label)));
    render("Account",to_pssz(&Account{accountNum:c(),authService:c(),authSequence:2,txSequence:0,fullName:label,state:0}));
    render("AccountAs",to_pssz(&Account{accountNum:c(),authService:c(),authSequence:2,txSequence:0,fullName:label,state:2}));
    render("AccountBoth",to_pssz(&Account{accountNum:c(),authService:c(),authSequence:2,txSequence:0,fullName:label,state:3}));
    render("setSubName",to_pssz(&Label{child:c(),label:"pit".into()}));
    render("getSub",to_pssz(&Lookup{parent:p(),label:"pit".into()}));
    render("codeChanged",to_pssz(&Notify{account:c()}));
    render("setActAs",to_pssz(&Mode{child:c(),enabled:true,expectedAuth:c(),expectedSeq:2}));
    render("setCodeByHash",to_pssz(&Pin{service:c(),codeHash:[0x11;32],vmType:0,vmVersion:1}));
    render("canActAsSys",to_pssz(&Capability{child:c(),parent:p()}));
}
