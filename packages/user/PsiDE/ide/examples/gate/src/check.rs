#![no_std]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

pub const LIFE: u32 = 60;
pub const CLOCK_MARGIN: u32 = 5;

// The same time boundary as Tickets. This exercise checks time only.
#[no_mangle]
pub extern "C" fn fresh(now: u32, issued: u32) -> bool {
    u64::from(now) + u64::from(CLOCK_MARGIN) >= u64::from(issued)
        && u64::from(now) < u64::from(issued) + u64::from(LIFE)
}
