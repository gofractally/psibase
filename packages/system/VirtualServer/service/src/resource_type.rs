use psibase::abort_message;

// Described to both GraphQL layers: async-graphql's `Enum` for a query sent
// as text, and a PSIO enum (one byte on the wire, the same names as text)
// for one sent as pql.
#[derive(
    async_graphql::Enum, Copy, Clone, Eq, PartialEq, Hash, Debug,
    psio::JsonText, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema,
)]
#[repr(u8)]
pub enum ResourceType {
    #[psio(name = "CPU")]
    Cpu = 0,
    #[psio(name = "NET")]
    Net = 1,
    #[psio(name = "DISK")]
    Disk = 2,
}
psio::graphql_scalar!(ResourceType);

impl ResourceType {
    pub const fn as_id(self) -> u8 {
        match self {
            ResourceType::Cpu => 0,
            ResourceType::Net => 1,
            ResourceType::Disk => 2,
        }
    }

    pub fn from_id(id: u8) -> Self {
        match id {
            0 => ResourceType::Cpu,
            1 => ResourceType::Net,
            2 => ResourceType::Disk,
            _ => abort_message(&format!("Unknown resource id: {id}")),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            ResourceType::Cpu => "CPU",
            ResourceType::Net => "Net",
            ResourceType::Disk => "Disk",
        }
    }

    pub const fn measurement_unit(self) -> &'static str {
        match self {
            ResourceType::Cpu => "ms",
            ResourceType::Net => "bytes",
            ResourceType::Disk => "bytes",
        }
    }
}
