//! The wasm configuration: `psibase::VMOptions` (`libraries/psibase/common/
//! include/psibase/block.hpp`) and the ceiling of each member
//! (`vmOptionCeilings`, `PsizamPolicy.hpp`).

use std::fmt;

/// One member of [`VmOptions`]: its C++ name, default, ceiling and accessors.
/// The order of [`VmOptions::MEMBERS`] is the order of the C++ struct and of
/// `vmOptionCeilings`.
pub struct Member {
    pub name: &'static str,
    pub default: u32,
    pub ceiling: u32,
    pub get: fn(&VmOptions) -> u32,
    pub set: fn(&mut VmOptions, u32),
}

macro_rules! vm_options {
    ($( $(#[$doc:meta])* $name:ident = $default:expr, ceiling $ceiling:expr; )*) => {
        /// The limits admission applies. Field for field `psibase::VMOptions`;
        /// a chain stores one in its wasm configuration row.
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct VmOptions {
            $( $(#[$doc])* pub $name: u32, )*
        }

        impl Default for VmOptions {
            /// The defaults of the C++ struct.
            fn default() -> Self {
                VmOptions { $( $name: $default, )* }
            }
        }

        impl VmOptions {
            /// Every member, in the order of the C++ struct.
            pub const MEMBERS: &'static [Member] = &[
                $( Member {
                    name: stringify!($name),
                    default: $default,
                    ceiling: $ceiling,
                    get: |o| o.$name,
                    set: |o, v| o.$name = v,
                }, )*
            ];
        }
    };
}

vm_options! {
    /// Bytes of mutable globals (i32/f32 4, i64/f64 8, v128 16, references 8).
    max_mutable_global_bytes = 1024, ceiling 1_600_000;
    /// Linear memory, initial and grown, in 64 KiB pages.
    max_pages = 512, ceiling 65_536;
    /// Table elements, initial and grown. THE CEILING IS WHAT A SLOT OF THE
    /// ENGINE'S INSTANCE POOL HOLDS (`POOL_TABLE_ELEMENTS` of the engine's
    /// configuration). In a slot the engine grows a table no further,
    /// whatever the limits say; out of a slot a table grows to the limit;
    /// and which of the two an instance has is a node's own matter. Under
    /// limits above a slot two nodes would answer one `table.grow`
    /// differently (gofractally/psibase#3399). The two numbers are held
    /// equal by a test of the engine (`tests/engine.rs`).
    max_table_elements = 8192, ceiling 65_536;
    /// Stack budget of a transaction. Not an acceptance limit: a function
    /// that costs more than is left traps when it is called.
    max_stack_bytes = 1024 * 1024, ceiling 16 * 1024 * 1024;
    max_module_bytes = 8 * 1024 * 1024, ceiling 15 * 1024 * 1024;
    max_type_section_elements = 4096, ceiling 60_000;
    max_import_section_elements = 256, ceiling 10_000;
    max_function_section_elements = 20_000, ceiling 100_000;
    max_table_section_elements = 1, ceiling 1;
    max_memory_section_elements = 1, ceiling 1;
    max_global_section_elements = 1024, ceiling 100_000;
    max_export_section_elements = 256, ceiling 10_000;
    max_element_section_elements = 256, ceiling 100_000;
    max_data_section_elements = 16_384, ceiling 100_000;
    /// Items of one element segment.
    max_element_segment_elements = 65_536, ceiling 10_000_000;
    /// Bytes of one data segment.
    max_data_segment_bytes = 8 * 1024 * 1024, ceiling 15 * 1024 * 1024;
    /// Bytes of an import module name, an import or export name, and a custom
    /// section's name.
    max_symbol_bytes = 1024, ceiling 100_000;
    /// 1 + over imports and exports: 2 + parameters + results for a function,
    /// 1 for anything else.
    max_type_size = 100_000, ceiling 999_999;
    max_function_params = 64, ceiling 1_000;
    max_function_results = 16, ceiling 16;
    /// Parameters plus declared locals.
    max_function_locals = 2048, ceiling 50_000;
    /// Bytes of parameters, locals and the deepest operand stack: the
    /// function's stack cost less 16.
    max_func_local_bytes = 65_536, ceiling 16 * 1024 * 1024;
    /// Bytes of a function body, locals declarations included.
    max_code_bytes = 1024 * 1024, ceiling 7_654_321;
    max_br_table_elements = 4096, ceiling 65_520;
    /// Blocks, loops and ifs open at once, the function itself included.
    max_nested_structures = 1024, ceiling 100_000;
    /// Parameters of a block, loop or if.
    max_block_params = 16, ceiling 16;
    /// Over the blocks, loops and ifs of a function: (edges into its label) x
    /// (locals written inside it + operands the label takes).
    max_branch_local_pairs = 524_288, ceiling 4_194_304;
    /// The sum of that over the functions of a module.
    max_module_branch_local_pairs = 4_194_304, ceiling 16_777_216;
}

/// A member of the configuration is above its ceiling
/// (`checkVMOptionCeilings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboveCeiling {
    pub member: &'static str,
    pub value: u32,
    pub ceiling: u32,
}

impl fmt::Display for AboveCeiling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "wasm configuration: {} is {}, above its ceiling of {}",
            self.member, self.value, self.ceiling
        )
    }
}

impl std::error::Error for AboveCeiling {}

/// A member of the configuration is under its floor: with less, nothing
/// runs under the configuration, whatever the code is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnderFloor {
    pub member: &'static str,
    pub value: u32,
    pub floor: u32,
}

impl fmt::Display for UnderFloor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "wasm configuration: {} is {}, under its floor of {}",
            self.member, self.value, self.floor
        )
    }
}

impl std::error::Error for UnderFloor {}

impl VmOptions {
    /// `vmOptionsAtCeiling()`: every member at its ceiling.
    pub fn at_ceiling() -> Self {
        let mut options = VmOptions::default();
        for member in Self::MEMBERS {
            (member.set)(&mut options, member.ceiling);
        }
        options
    }

    /// `checkVMOptionCeilings`: the first member above its ceiling, if any.
    /// The node applies this when a configuration row is written
    /// (`verifyWasmConfigRow`); admission itself does not, in C++ or here.
    pub fn check_ceilings(&self) -> Result<(), AboveCeiling> {
        for member in Self::MEMBERS {
            let value = (member.get)(self);
            if value > member.ceiling {
                return Err(AboveCeiling {
                    member: member.name,
                    value,
                    ceiling: member.ceiling,
                });
            }
        }
        Ok(())
    }

    /// WHETHER THE STACK OF THIS CONFIGURATION IS AT LEAST `floor`, the
    /// least the function costs that code is entered by under it
    /// ([`least_stack_of_entry`](super::least_stack_of_entry)): with less,
    /// that function is not entered, whatever the code is. The node asks
    /// it where a configuration row is written, and of the limits a
    /// claim's code is run under before any claim is looked at
    /// (doc/consensus/claims-build.md, 4.3, B2d); the floor is the
    /// node's, by the entry points of the runs that read the row.
    pub fn check_stack_floor(&self, floor: u32) -> Result<(), UnderFloor> {
        if self.max_stack_bytes < floor {
            return Err(UnderFloor {
                member: "max_stack_bytes",
                value: self.max_stack_bytes,
                floor,
            });
        }
        Ok(())
    }

    /// The member with this C++ name.
    pub fn member(name: &str) -> Option<&'static Member> {
        Self::MEMBERS.iter().find(|m| m.name == name)
    }
}

/// Constants of `VMOptions` and `NativeVMOptions` that the parser reads: the
/// proposal switches and the accounting flags. They are constants in C++ too
/// (`static constexpr`), so no configuration row can change them.
///
/// The code behind a switch that is off is NOT ported: turning one on here
/// means porting what psizam's parser does behind it (see NOTES.md).
pub(crate) mod policy {
    /// `VMOptions::enable_simd`
    pub const SIMD: bool = true;
    /// `VMOptions::enable_bulk_memory`
    pub const BULK_MEMORY: bool = true;
    /// `NativeVMOptions::enable_atomics`
    pub const ATOMICS: bool = true;
    /// `NativeVMOptions::enable_relaxed_simd`
    pub const RELAXED_SIMD: bool = true;
    /// `NativeVMOptions::enable_sign_ext`
    pub const SIGN_EXT: bool = true;
    /// `NativeVMOptions::enable_nontrapping_fptoint`
    pub const NONTRAPPING_FPTOINT: bool = true;
    /// `NativeVMOptions::enable_exception_handling`, and `PSIZAM_DISABLE_EH`
    /// in the build, which forces it off whatever the options say.
    pub const EXCEPTION_HANDLING: bool = false;
    // `NativeVMOptions::enable_tail_calls` is not a switch of the build: it
    // follows the code version (`admission::admits_tail_calls`).
    /// `NativeVMOptions::enable_typed_references`
    pub const TYPED_REFERENCES: bool = false;
    /// `NativeVMOptions::enable_const_defined_globals`
    pub const CONST_DEFINED_GLOBALS: bool = false;
    /// `NativeVMOptions::enable_memory64`
    pub const MEMORY64: bool = false;
    /// `NativeVMOptions::enable_extended_const`
    pub const EXTENDED_CONST: bool = false;
    /// `NativeVMOptions::max_func_local_bytes_flags`: params | locals | stack.
    pub const COUNT_PARAMS: bool = true;
    pub const COUNT_LOCALS: bool = true;
    pub const COUNT_STACK: bool = true;

    // The switches that are off must stay off until their code is ported.
    const _: () = assert!(
        SIMD && BULK_MEMORY
            && ATOMICS
            && RELAXED_SIMD
            && SIGN_EXT
            && NONTRAPPING_FPTOINT
            && !EXCEPTION_HANDLING
            && !TYPED_REFERENCES
            && !CONST_DEFINED_GLOBALS
            && !MEMORY64
            && !EXTENDED_CONST
            && COUNT_PARAMS
            && COUNT_LOCALS
            && COUNT_STACK
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_at_or_below_ceilings() {
        assert!(VmOptions::default().check_ceilings().is_ok());
        assert!(VmOptions::at_ceiling().check_ceilings().is_ok());
        assert_eq!(VmOptions::MEMBERS.len(), 28);
        let mut options = VmOptions::at_ceiling();
        options.max_pages += 1;
        let error = options.check_ceilings().unwrap_err();
        assert_eq!(
            error.to_string(),
            "wasm configuration: max_pages is 65537, above its ceiling of 65536"
        );
    }

    #[test]
    fn members_round_trip() {
        let mut options = VmOptions::default();
        for (i, member) in VmOptions::MEMBERS.iter().enumerate() {
            assert_eq!((member.get)(&options), member.default, "{}", member.name);
            (member.set)(&mut options, i as u32 + 7);
        }
        for (i, member) in VmOptions::MEMBERS.iter().enumerate() {
            assert_eq!((member.get)(&options), i as u32 + 7);
        }
    }
}
