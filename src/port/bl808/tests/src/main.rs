//! Maintained M0 scheduler/peripheral boundary check, without WLAN or heap.
#![no_std]
#![no_main]
#![allow(static_mut_refs)]

use core::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use lattice_vertex::{
    kernel::{
        tasks::{self, StaticTask_t},
        timers, Edge, Interrupt, Pull,
    },
    port::{
        self,
        bl808::{self, hal},
    },
    sync::{TaskContext, TaskHandle},
    types::*,
};
mod capture;

const CLOCKS: hal::clock::BootClocks = hal::clock::BootClocks {
    crystal_hz: 40_000_000,
    m0_timer_source_hz: 320_000_000,
};
const TEST_IRQ: u16 = 16; // Unused by this image; edge-pended through CLIC.
static mut REPORT_STACK: [StackType_t; 2048] = [0; 2048];
static mut REPORT_TCB: StaticTask_t = StaticTask_t::new();
static mut FIRST_STACK: [StackType_t; 512] = [0; 512];
static mut FIRST_TCB: StaticTask_t = StaticTask_t::new();
static mut SECOND_STACK: [StackType_t; 512] = [0; 512];
static mut SECOND_TCB: StaticTask_t = StaticTask_t::new();
static mut TIMER: timers::StaticTimer_t = timers::StaticTimer_t::new();
static mut TIMER_STACK: [StackType_t; 1024] = [0; 1024];
static mut TIMER_TCB: StaticTask_t = StaticTask_t::new();
static mut REPORT_HANDLE: TaskHandle_t = core::ptr::null_mut();
static mut UART: Option<hal::uart::Uart0> = None;
static mut WDT: Option<hal::watchdog::Watchdog> = None;
static mut DRIVE: Option<hal::gpio::Pin> = None;
static mut INPUTS: Option<[Interrupt; 2]> = None;
static ISR_SEEN: AtomicBool = AtomicBool::new(false);
static LOW_RESUMED: AtomicBool = AtomicBool::new(false);
static FIRST_RUNS: AtomicU32 = AtomicU32::new(0);
static SECOND_RUNS: AtomicU32 = AtomicU32::new(0);
static FAILURES: AtomicU32 = AtomicU32::new(0);
static DEADLINES: AtomicU32 = AtomicU32::new(0);
static EDGES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
fn write_log(args: core::fmt::Arguments<'_>) {
    // The boot/reporter path owns UART; panic masks interrupts before logging.
    unsafe {
        let _ = hal::uart::console_write(args);
    }
}
macro_rules! log { ($($args:tt)*) => { write_log(format_args!($($args)*)) }; }
core::arch::global_asm!(include_str!("start.S"));
core::arch::global_asm!(include_str!("canaries.S"));
extern "C" {
    fn register_loop(counter: &AtomicU32, failures: &AtomicU32, canary: u32) -> !;
    fn interrupt_fp_clobber();
    static __flash_lma: u8;
    static mut __flash_ram: u8;
    static mut __flash_ram_end: u8;
}

fn wake() {
    ISR_SEEN.store(port::xPortIsInsideInterrupt() == pdTRUE, Relaxed);
    let mut woken = pdFALSE;
    unsafe {
        interrupt_fp_clobber();
        tasks::vTaskNotifyGiveFromISR(REPORT_HANDLE, &mut woken);
    }
    port::portYIELD_FROM_ISR(woken);
}
fn edge(index: usize) {
    assert_eq!(port::xPortIsInsideInterrupt(), pdTRUE);
    EDGES[index].fetch_add(1, Relaxed);
}
extern "C" fn stack_overflow(_: TaskHandle_t, _: *const u8) {
    panic!("task stack overflow");
}
unsafe extern "C" fn deadline(_: TimerHandle_t) {
    check_context(core::ptr::addr_of!(TIMER_STACK).cast(), 1024);
    DEADLINES.fetch_add(1, Relaxed);
}

fn check_context(base: *const StackType_t, words: usize) {
    let (sp, level): (usize, u32);
    unsafe {
        core::arch::asm!("mv {}, sp", "csrr {}, 0x346",
            out(reg) sp, out(reg) level, options(nomem, nostack));
    }
    let bottom = base as usize;
    assert!(
        bottom <= sp && sp < bottom + words * core::mem::size_of::<StackType_t>(),
        "task SP {sp:#010x} outside stack at {bottom:#010x}"
    );
    assert_eq!(level >> 24, 0, "task retained an interrupt level");
}

extern "C" fn first(_: *mut c_void) {
    check_context(core::ptr::addr_of!(FIRST_STACK).cast(), 512);
    capture::phase(2);
    log!("TASK worker: pending edge IRQ16\r\n");
    port::portENTER_CRITICAL();
    port::portENTER_CRITICAL();
    assert_eq!(port::xPortIsInsideInterrupt(), pdFALSE);
    bl808::pend_interrupt(TEST_IRQ).unwrap();
    port::portYIELD();
    port::portEXIT_CRITICAL();
    assert!(!ISR_SEEN.load(Relaxed), "nested critical mask lost");
    port::portEXIT_CRITICAL();
    LOW_RESUMED.store(true, Relaxed);
    unsafe { register_loop(&FIRST_RUNS, &FAILURES, 0x1234) }
}
extern "C" fn second(_: *mut c_void) {
    check_context(core::ptr::addr_of!(SECOND_STACK).cast(), 512);
    unsafe { register_loop(&SECOND_RUNS, &FAILURES, 0x5678) }
}
extern "C" fn report(_: *mut c_void) {
    check_context(core::ptr::addr_of!(REPORT_STACK).cast(), 2048);
    let context = unsafe { TaskContext::assume() };
    capture::phase(1);
    log!("TASK reporter: waiting for IRQ wake\r\n");
    assert_eq!(unsafe { tasks::ulTaskNotifyTake(pdTRUE, portMAX_DELAY) }, 1);
    assert!(
        ISR_SEEN.load(Relaxed) && !LOW_RESUMED.load(Relaxed),
        "ISR wake/preemption"
    );
    log!("PASS IRQ wake: one notification, higher-priority task resumed\r\n");
    capture::phase(3);
    // Establish tick delivery without depending on the delayed-task list. A
    // bounded hardware-clock wait can report a disabled/starved tick source.
    let tick = tasks::xTaskGetTickCount();
    let before = hal::time::now_us().unwrap();
    let delivered = hal::time::PollBudget::new(20_000, 2_000_000)
        .wait(|| tasks::xTaskGetTickCount().wrapping_sub(tick) >= 3);
    if delivered.is_err() {
        let level: u32;
        unsafe {
            core::arch::asm!("csrr {}, 0x346", out(reg) level, options(nomem, nostack));
        }
        // The panic handler stops the watchdog before formatting this dump.
        panic!(
            "MTIME tick delivery stopped: ticks={} elapsed_us={} delivery={:?} mintstatus={:#010x} trap={:?} timer_irq={:?} timer={:?}",
            tasks::xTaskGetTickCount().wrapping_sub(tick),
            hal::time::now_us().unwrap() - before,
            delivered,
            level,
            hal::interrupt::Trap::current(),
            hal::interrupt::timer_registers(),
            hal::time::register_words(),
        );
    }
    // Each completed phase earns a fresh watchdog interval. Serial diagnostics
    // must not consume the next phase's budget; stalled phases still reset.
    unsafe {
        WDT.as_mut().unwrap().feed();
    }
    log!("PASS tick delivery\r\n");
    let start = tasks::xTaskGetTickCount();
    let us = hal::time::now_us().unwrap();
    capture::phase(4);
    lattice_vertex::delay(&context, 25);
    check_context(core::ptr::addr_of!(REPORT_STACK).cast(), 2048);
    capture::phase(5);
    assert!(tasks::xTaskGetTickCount().wrapping_sub(start) >= 25);
    assert!(hal::time::now_us().unwrap() - us >= 24_000);
    assert!(FIRST_RUNS.load(Relaxed) > 0 && SECOND_RUNS.load(Relaxed) > 0);
    assert_eq!(FAILURES.load(Relaxed), 0);
    assert!(DEADLINES.load(Relaxed) > 0);
    log!("PASS timed delay: workers and timer daemon advanced\r\n");
    unsafe {
        WDT.as_mut().unwrap().feed();
    }
    // Exercise tick debt beyond one ISR's catch-up budget, without flash writes.
    capture::phase(6);
    port::portENTER_CRITICAL();
    let tick = tasks::xTaskGetTickCount();
    let us = hal::time::now_us().unwrap();
    while hal::time::now_us().unwrap() - us < 80_000 {
        core::hint::spin_loop();
    }
    assert_eq!(tasks::xTaskGetTickCount(), tick);
    port::portEXIT_CRITICAL();
    capture::phase(7);
    lattice_vertex::delay(&context, 2);
    capture::phase(8);
    assert!(
        tasks::xTaskGetTickCount().wrapping_sub(tick) >= 80,
        "lost elapsed ticks"
    );
    log!(
        "PASS scheduler: IRQ wake, nested masks, preemption, integer/FP, timers, tick catch-up\r\n"
    );
    log!("Commands: G GPIO18->16+17; F read flash; W scratch write (opt-in build); R watchdog reset\r\n");
    capture::phase(capture::RUNNING);
    let mut samples = 0;
    loop {
        unsafe {
            WDT.as_mut().unwrap().feed();
        }
        assert_eq!(FAILURES.load(Relaxed), 0);
        let command = unsafe { UART.as_mut().unwrap().try_read() };
        match command {
            Some(b'G') => gpio_check(&context),
            Some(b'F') => flash_check(false),
            Some(b'W') => flash_check(true),
            Some(b'R') => {
                log!("RESET watchdog 100ms\r\n");
                unsafe {
                    hal::system::reset(WDT.take().unwrap(), CLOCKS.crystal_hz).unwrap();
                }
            }
            _ => {}
        }
        samples += 1;
        if samples % 10 == 0 {
            log!(
                "KERNEL tick={} task1={} task2={} deadlines={} failures={}\r\n",
                tasks::xTaskGetTickCount(),
                FIRST_RUNS.load(Relaxed),
                SECOND_RUNS.load(Relaxed),
                DEADLINES.load(Relaxed),
                FAILURES.load(Relaxed)
            );
        }
        lattice_vertex::delay(&context, 100);
    }
}
fn gpio_check(context: &TaskContext) {
    unsafe {
        let inputs = INPUTS.as_ref().unwrap();
        DRIVE.as_mut().unwrap().write(false);
        lattice_vertex::delay(context, 2);
        for count in &EDGES {
            count.store(0, Relaxed);
        }
        inputs[1].disable();
        DRIVE.as_mut().unwrap().write(true);
        lattice_vertex::delay(context, 2);
        let levels = (inputs[0].level(), inputs[1].level());
        DRIVE.as_mut().unwrap().write(false);
        lattice_vertex::delay(context, 2);
        let counts = (EDGES[0].load(Relaxed), EDGES[1].load(Relaxed));
        inputs[1].enable();
        DRIVE.as_mut().unwrap().write(true);
        lattice_vertex::delay(context, 2);
        DRIVE.as_mut().unwrap().write(false);
        lattice_vertex::delay(context, 2);
        let after = (EDGES[0].load(Relaxed), EDGES[1].load(Relaxed));
        log!(
            "GPIO levels={:?} masked={:?} rearmed={:?} pass={}\r\n",
            levels,
            counts,
            after,
            levels == (true, true) && counts == (2, 0) && after == (4, 2)
        );
    }
}
fn flash_check(write: bool) {
    let configured = option_env!("BL808_FLASH_SCRATCH");
    if write && configured.is_none() {
        log!("WRITE disabled: rebuild with an explicitly reserved scratch sector\r\n");
        return;
    }
    let base = configured
        .map(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).expect("scratch hex address"))
        .unwrap_or(0xfff000);
    assert!(base >= 0xf00000 && base <= 0xfff000 && base % 4096 == 0);
    let ram =
        core::ptr::addr_of!(__flash_ram) as usize..core::ptr::addr_of!(__flash_ram_end) as usize;
    let result = (|| {
        let mut flash = unsafe {
            hal::flash::Flash::claim(
                hal::flash::Geometry {
                    jedec: [0xef, 0x60, 0x18],
                    capacity: 1 << 24,
                },
                base..base + 4096,
                ram,
            )?
        };
        let mut bytes = [0; 300];
        if write {
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = (i as u8).wrapping_mul(17);
            }
            flash.erase(0, 4096)?;
            flash.write(123, &bytes)?;
        }
        flash.read(123, &mut bytes)?;
        if write {
            for (i, byte) in bytes.iter().enumerate() {
                assert_eq!(*byte, (i as u8).wrapping_mul(17));
            }
        }
        Ok::<(), hal::flash::Error>(())
    })();
    log!(
        "FLASH base={:#x} write={} result={:?}\r\n",
        base,
        write,
        result
    );
}

#[no_mangle]
extern "C" fn boot() -> ! {
    unsafe {
        let mut pins =
            hal::gpio::Gpio::claim((1 << 14) | (1 << 15) | (1 << 16) | (1 << 17) | (1 << 18));
        UART = Some(
            hal::uart::Uart0::initialize(
                pins.take(14).unwrap(),
                pins.take(15),
                CLOCKS.crystal_hz,
                460_800,
            )
            .unwrap(),
        );
        log!("BOOT BL808 M0 Vertex HAL b442061\r\n");
        let mut wdt = hal::watchdog::Watchdog::claim();
        let cause = hal::system::reset_cause(&mut wdt);
        log!("RESET cause={:?}\r\n", cause);
        wdt.disable();
        capture::initialize(cause == hal::system::ResetCause::Watchdog);
        wdt.clear_reset_status();
        let (inherited_mode, scratch, inherited_cache): (u32, u32, u32);
        core::arch::asm!("csrr {}, 0x7e1", "csrr {}, mscratch", "csrr {}, 0x7c1",
            out(reg) inherited_mode, out(reg) scratch, out(reg) inherited_cache, options(nomem, nostack));
        bl808::initialize(CLOCKS).unwrap();
        let (mode, cache): (u32, u32);
        core::arch::asm!("csrr {}, 0x7e1", "csrr {}, 0x7c1",
            out(reg) mode, out(reg) cache, options(nomem, nostack));
        log!(
            "CPU stack mode: mexstatus={:#010x}->{:#010x} inherited_mscratch={:#010x}\r\n",
            inherited_mode,
            mode,
            scratch
        );
        log!(
            "CPU instruction cache: mhcr={:#010x}->{:#010x}\r\n",
            inherited_cache,
            cache
        );
        capture::install();
        hal::dma::select_full_wram().unwrap();
        let ram = core::ptr::addr_of_mut!(__flash_ram);
        let length = core::ptr::addr_of!(__flash_ram_end) as usize - ram as usize;
        hal::system::relocate_code(core::ptr::addr_of!(__flash_lma), ram, length);
        bl808::on_interrupt(TEST_IRQ, hal::interrupt::Trigger::Rising, 2, wake);
        INPUTS = Some([
            bl808::on_edge(pins.take(16).unwrap(), Pull::Down, Edge::Either, || edge(0)),
            bl808::on_edge(pins.take(17).unwrap(), Pull::Down, Edge::Either, || edge(1)),
        ]);
        let mut drive = pins.take(18).unwrap();
        drive.output(hal::gpio::Drive::Level0, false);
        DRIVE = Some(drive);
        let context = TaskContext::assume();
        assert_eq!(
            tasks::vTaskSetStackOverflowHook(Some(stack_overflow)),
            pdPASS
        );
        assert_eq!(
            timers::vTimerSetTimerTaskMemory(
                &mut TIMER_TCB,
                TIMER_STACK.as_mut_ptr(),
                TIMER_STACK.len()
            ),
            pdPASS
        );
        REPORT_HANDLE = TaskHandle::spawn_static(
            &context,
            b"report",
            &mut REPORT_STACK,
            &mut REPORT_TCB,
            3,
            report,
        )
        .unwrap()
        .as_raw();
        TaskHandle::spawn_static(
            &context,
            b"first",
            &mut FIRST_STACK,
            &mut FIRST_TCB,
            1,
            first,
        )
        .unwrap();
        TaskHandle::spawn_static(
            &context,
            b"second",
            &mut SECOND_STACK,
            &mut SECOND_TCB,
            1,
            second,
        )
        .unwrap();
        let timer = timers::xTimerCreateStatic(
            b"deadline\0".as_ptr(),
            10,
            pdTRUE,
            core::ptr::null_mut(),
            deadline,
            &mut TIMER,
        );
        assert!(!timer.is_null());
        assert_eq!(timers::xTimerStart(timer, 0), pdPASS);
        log!(
            "TASKS report={:p} first={:p} second={:p} timer={:p}\r\n",
            core::ptr::addr_of!(REPORT_TCB),
            core::ptr::addr_of!(FIRST_TCB),
            core::ptr::addr_of!(SECOND_TCB),
            core::ptr::addr_of!(TIMER_TCB)
        );
        wdt.configure_crystal(CLOCKS.crystal_hz, 400).unwrap();
        wdt.start().unwrap();
        WDT = Some(wdt);
        log!("START {} (no heap, no WLAN)\r\n", port::portARCH_NAME);
        lattice_vertex::start_scheduler(context)
    }
}
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    port::portDISABLE_INTERRUPTS();
    // Stop automatic resets so the failure remains readable; R tests reset separately.
    unsafe {
        if let Some(wdt) = WDT.as_mut() {
            wdt.disable();
        }
    }
    log!("FAIL {}\r\n", info);
    hal::system::halt()
}
