#![no_std]
#![no_main]

use embassy_nrf::nvmc::Nvmc;
use lattice_nrf52840_boot::{prepare_boot, watchdog, BootState, LOADER_LAYOUT};

#[used]
#[link_section = ".lattice_layout"]
static LAYOUT: [u32; 16] = LOADER_LAYOUT.descriptor();

#[cortex_m_rt::entry]
fn main() -> ! {
    let p = embassy_nrf::init(Default::default());
    // A debugger/core-only handoff may retain a running watchdog. Give the
    // bounded swap its own interval, then a fresh interval to the trial.
    watchdog::feed();
    // Only the selected application's slots enter the swap algorithm. Loader
    // and configuration are excluded; XIAO also preserves its factory regions.
    let (_, state) = prepare_boot(Nvmc::new(p.NVMC), LOADER_LAYOUT).unwrap_or_else(|_| recovery());
    let vectors = unsafe { &*(LOADER_LAYOUT.active_start as *const [u8; 8]) };
    if !LOADER_LAYOUT.valid_vectors(LOADER_LAYOUT.image_capacity(), vectors) {
        recovery();
    }
    // Arm after the full-slot swap, before any candidate instruction executes.
    if state == BootState::Swap {
        watchdog::start();
        watchdog::feed();
    }
    unsafe {
        cortex_m::interrupt::disable();
        let mut core = cortex_m::Peripherals::steal();
        core.SYST.disable_interrupt();
        core.SYST.disable_counter();
        core.SCB.icsr.write((1 << 25) | (1 << 27)); // clear SysTick/PendSV
        for n in 0..2 {
            core.NVIC.icer[n].write(u32::MAX);
            core.NVIC.icpr[n].write(u32::MAX);
        }
        core.SCB.vtor.write(LOADER_LAYOUT.active_start);
        cortex_m::register::basepri::write(0);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        cortex_m::interrupt::enable();
        cortex_m::asm::bootload(LOADER_LAYOUT.active_start as *const u32)
    }
}

fn recovery() -> ! {
    #[cfg(feature = "full-flash")]
    {
        // A bare board has no factory USB loader. Leave GPIO at reset defaults
        // and keep SWD recovery available rather than resetting into nothing.
        cortex_m::interrupt::disable();
        loop {
            watchdog::feed();
            cortex_m::asm::nop();
        }
    }
    #[cfg(not(feature = "full-flash"))]
    {
        // Factory serial DFU entry, also used by the existing kernel USB fixture.
        embassy_nrf::pac::POWER
            .gpregret()
            .write(|w| w.set_gpregret(0x4e));
        cortex_m::peripheral::SCB::sys_reset()
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    recovery()
}
