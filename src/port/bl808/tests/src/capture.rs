//! Fixture-owned retained trap ring. The production port has no capture hook.
use core::ptr::{addr_of_mut, read_volatile, write_volatile};
const MAGIC: u32 = 0x4c564254;
pub const RUNNING: u32 = 9;
core::arch::global_asm!(include_str!("capture.S"));
extern "C" {
    static mut boot_capture: [u32; 132];
    fn capture_entry();
}

/// MIE is off, UART is initialized and watchdog disabled. BootROM retention is
/// checked by magic; only raw values are printed, never dereferenced as pointers.
pub unsafe fn initialize(watchdog: bool) {
    let data = addr_of_mut!(boot_capture).cast::<u32>();
    let valid = read_volatile(data) == MAGIC;
    if watchdog && valid && read_volatile(data.add(2)) != RUNNING {
        let count = read_volatile(data.add(1));
        super::write_log(format_args!(
            "TRACE prior boot phase={} count={} frozen={}\r\n",
            read_volatile(data.add(2)),
            count,
            read_volatile(data.add(3))
        ));
        for i in 0..count.min(16) {
            let index = count.wrapping_sub(count.min(16)).wrapping_add(i);
            let entry = data.add(4 + (index as usize & 15) * 8);
            let words = core::array::from_fn::<_, 8, _>(|n| read_volatile(entry.add(n)));
            super::write_log(format_args!("TRACE {} cause={:#010x} pc={:#010x} task={:#010x} sp={:#010x} status={:#010x} cycle={} value={:#010x} level={:#010x}\r\n",
                index, words[0], words[1], words[2], words[3], words[4], words[5], words[6], words[7]));
        }
    } else if watchdog && !valid {
        super::write_log(format_args!(
            "TRACE unavailable (first capture boot or SRAM not retained)\r\n"
        ));
    }
    for i in 0..132 {
        write_volatile(data.add(i), 0);
    }
    write_volatile(data, MAGIC);
}
pub fn phase(value: u32) {
    unsafe {
        write_volatile(addr_of_mut!(boot_capture).cast::<u32>().add(2), value);
    }
}
/// Called after port initialization while MIE is still off. Every entry forwards
/// to the unchanged kernel trap after restoring its three scratch registers.
pub unsafe fn install() {
    super::hal::interrupt::install_vector(capture_entry as *const () as usize).unwrap();
}
