#![no_std]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

// Reserve another table when any guests remain after filling whole tables.
#[no_mangle]
pub extern "C" fn tables(guests: u32, seats: u32) -> u32 {
    if seats == 0 {
        return 0;
    }
    guests / seats + u32::from(guests % seats != 0)
}
