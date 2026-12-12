// SPDX-License-Identifier: MIT
// Adapted from this kernel's FreeRTOS-derived ESP32-C6/RV32 port.
//! BL808 M0/E907, single hart, machine mode. The pinned HAL owns peripherals;
//! this port owns trap entry, task contexts, MTIME comparison and IRQ dispatch.
//! Handlers are non-nesting and must remain bounded; all FromISR paths mask MIE.
//! No WLAN transport or product OTA layout is implied by selecting this port.

use crate::{config::configTICK_RATE_HZ, kernel::tasks, types::*};
pub use bl808_hal as hal;
use core::{arch::asm, ffi::c_void};
mod context;
mod input;
use context::Frame;
pub use input::on_edge;

pub const portSTACK_GROWTH: BaseType_t = -1;
pub const portBYTE_ALIGNMENT: usize = 16;
pub const portARCH_NAME: &str = "BL808 M0/E907 RV32IMAF CLIC";

#[repr(C, align(16))]
struct InterruptStack([u8; 4096]);
static mut IRQ_STACK: InterruptStack = InterruptStack([0; 4096]);
static mut CLIC: Option<hal::interrupt::Clic> = None;
static mut TIMER: Option<hal::time::Monotonic> = None;
static mut NEXT_TICK: u64 = 0;
static mut CRITICAL_NESTING: usize = 0;
static mut CRITICAL_MSTATUS: u32 = 0;
static mut IN_INTERRUPT: bool = false;
static mut RUNNING: bool = false;
static mut SWITCH_REQUIRED: bool = false;
// Only registered sources consume slots; no table sized for all 4096 CLIC IDs.
#[derive(Clone, Copy)]
struct Handler {
    source: u16,
    trigger: hal::interrupt::Trigger,
    action: fn(),
}
static mut HANDLERS: [Option<Handler>; 8] = [None; 8];
const TICK_US: u64 = 1_000_000 / configTICK_RATE_HZ as u64;
const _: () = assert!(1_000_000 % configTICK_RATE_HZ == 0);
const _: () = assert!(core::mem::size_of::<hal::system::FpContext>() == 144);

core::arch::global_asm!(include_str!("bl808/context.S"));
core::arch::global_asm!(".set lattice_bl808_irq_stack_top, {stack} + 4096", stack = sym IRQ_STACK);
extern "C" {
    fn lattice_bl808_configure_stack() -> u32;
    fn lattice_bl808_configure_fetch() -> u32;
    fn lattice_bl808_trap();
    fn lattice_bl808_restore() -> !;
}

/// Own the M0 CPU, CLIC and MTIME. Remains globally masked until the first task.
///
/// # Safety
/// Call once on M0, with the board's boot clock profile established and all other
/// cores quiescent. The boot stack/vector must be valid. No other CLIC/MTIME
/// owners may exist. Keep the supplied timer source fixed and running.
pub unsafe fn initialize(clocks: hal::clock::BootClocks) -> Result<(), hal::time::Error> {
    portDISABLE_INTERRUPTS();
    assert!(CLIC.is_none(), "BL808 port already initialized");
    assert_eq!(
        tasks::xTaskGetSchedulerState(),
        tasks::taskSCHEDULER_NOT_STARTED
    );
    assert_eq!(
        lattice_bl808_configure_stack(),
        0,
        "E907 hardware stack mode still enabled"
    );
    IRQ_STACK.0[..32].fill(0xa5);
    hal::interrupt::install_vector(lattice_bl808_trap as *const () as usize).expect("CLIC vector");
    hal::system::initialize_core();
    assert_eq!(
        lattice_bl808_configure_fetch(),
        1,
        "E907 instruction cache unavailable"
    );
    let mut timer = hal::time::Monotonic::configure(clocks.m0_timer_source_hz)?;
    timer.park();
    let mut clic = hal::interrupt::Clic::initialize().expect("E907 CLIC");
    for (id, level) in [(hal::interrupt::SOFTWARE, 0), (hal::interrupt::MTIME, 1)] {
        clic.configure(id, hal::interrupt::Trigger::LevelHigh, level)
            .expect("scheduler IRQ");
    }
    hal::interrupt::set_software_pending(false);
    TIMER = Some(timer);
    CLIC = Some(clic);
    Ok(())
}

/// Register a bounded peripheral ISR before starting the scheduler. Reserved
/// software/timer/GPIO sources remain port-owned. The port clears CLIC edge
/// latches before calling the handler; peripheral conditions (including level
/// sources) are acknowledged by the handler's HAL peripheral. Sources arm at start.
pub fn on_interrupt(source: u16, trigger: hal::interrupt::Trigger, level: u8, action: fn()) {
    assert!(
        ![
            hal::interrupt::SOFTWARE,
            hal::interrupt::MTIME,
            hal::interrupt::GPIO
        ]
        .contains(&source),
        "reserved IRQ"
    );
    let saved = portSET_INTERRUPT_MASK_FROM_ISR();
    unsafe {
        assert!(!RUNNING, "declare IRQ before scheduler");
        let handlers = &mut *core::ptr::addr_of_mut!(HANDLERS);
        assert!(
            !handlers.iter().flatten().any(|h| h.source == source),
            "duplicate IRQ"
        );
        let slot = handlers
            .iter_mut()
            .find(|h| h.is_none())
            .expect("IRQ handler capacity");
        CLIC.as_mut()
            .expect("initialize port")
            .configure(source, trigger, level)
            .expect("CLIC source/priority");
        *slot = Some(Handler {
            source,
            trigger,
            action,
        });
    }
    portCLEAR_INTERRUPT_MASK_FROM_ISR(saved);
}

/// Pend a registered edge-triggered interrupt through its CLIC software latch.
/// Reserved scheduler and GPIO sources have their own peripheral mechanisms.
pub fn pend_interrupt(source: u16) -> Result<(), hal::interrupt::Error> {
    let mask = portSET_INTERRUPT_MASK_FROM_ISR();
    let result = unsafe {
        if HANDLERS.iter().flatten().any(|h| h.source == source) {
            CLIC.as_mut().unwrap().set_pending(source, true)
        } else {
            Err(hal::interrupt::Error::Source)
        }
    };
    portCLEAR_INTERRUPT_MASK_FROM_ISR(mask);
    result
}

#[inline(always)]
pub fn portSET_INTERRUPT_MASK_FROM_ISR() -> UBaseType_t {
    let saved;
    unsafe {
        asm!("csrrci {}, mstatus, 8", out(reg) saved, options(nostack));
    }
    saved
}
#[inline(always)]
pub fn portCLEAR_INTERRUPT_MASK_FROM_ISR(saved: UBaseType_t) {
    unsafe {
        asm!("csrci mstatus, 8", "csrs mstatus, {}", in(reg) (saved & 8), options(nostack));
    }
}
#[inline(always)]
pub fn portDISABLE_INTERRUPTS() {
    unsafe {
        asm!("csrci mstatus, 8", options(nostack));
    }
}
#[inline(always)]
pub fn portENABLE_INTERRUPTS() {
    unsafe {
        asm!("csrsi mstatus, 8", options(nostack));
    }
}
pub fn portENTER_CRITICAL() {
    let mask = portSET_INTERRUPT_MASK_FROM_ISR();
    unsafe {
        if CRITICAL_NESTING == 0 {
            CRITICAL_MSTATUS = mask;
        }
        CRITICAL_NESTING += 1;
    }
}
pub fn portEXIT_CRITICAL() {
    unsafe {
        assert!(CRITICAL_NESTING > 0, "unbalanced critical section");
        CRITICAL_NESTING -= 1;
        if CRITICAL_NESTING == 0 {
            portCLEAR_INTERRUPT_MASK_FROM_ISR(CRITICAL_MSTATUS);
        }
    }
}
pub fn portYIELD() {
    let mask = portSET_INTERRUPT_MASK_FROM_ISR();
    unsafe {
        SWITCH_REQUIRED = true;
    }
    hal::interrupt::set_software_pending(true);
    portCLEAR_INTERRUPT_MASK_FROM_ISR(mask);
}
pub fn portYIELD_FROM_ISR(required: BaseType_t) {
    if required != pdFALSE {
        portYIELD();
    }
}
pub use portYIELD_FROM_ISR as portEND_SWITCHING_ISR;
pub fn xPortIsInsideInterrupt() -> BaseType_t {
    unsafe { IN_INTERRUPT as BaseType_t }
}

/// # Safety
/// Supply unique stationary stack storage with space below `top` for the aligned
/// frame. The task must not return and `parameter` must outlive it.
pub unsafe fn pxPortInitialiseStack(
    top: *mut StackType_t,
    entry: TaskFunction_t,
    parameter: *mut c_void,
) -> *mut StackType_t {
    let (gp, tp, mxstatus): (u32, u32, u32);
    asm!("mv {}, gp", "mv {}, tp", "csrr {}, 0x7c0", out(reg) gp, out(reg) tp, out(reg) mxstatus, options(nostack));
    let frame = ((top as usize & !15) - core::mem::size_of::<Frame>()) as *mut Frame;
    frame.write(Frame::initial(
        entry as *const () as u32,
        parameter as u32,
        task_returned as *const () as u32,
        gp,
        tp,
        mxstatus,
    ));
    frame.cast()
}
extern "C" fn task_returned() -> ! {
    panic!("an RTOS task returned")
}

pub fn xPortStartScheduler() -> BaseType_t {
    portDISABLE_INTERRUPTS();
    unsafe {
        assert!(!RUNNING && CRITICAL_NESTING == 0);
        NEXT_TICK = TIMER
            .as_ref()
            .expect("initialize port")
            .now_us()
            .expect("MTIME")
            + TICK_US;
        TIMER.as_mut().unwrap().set_deadline_us(NEXT_TICK);
        let clic = CLIC.as_mut().unwrap();
        clic.enable(hal::interrupt::SOFTWARE, true).unwrap();
        clic.enable(hal::interrupt::MTIME, true).unwrap();
        for handler in HANDLERS.iter().flatten() {
            clic.enable(handler.source, true).unwrap();
        }
        input::start(clic);
        RUNNING = true;
        lattice_bl808_restore()
    }
}
pub fn vPortEndScheduler() {
    panic!("BL808 scheduler cannot return to the boot stack")
}

// Entry has saved all GPRs, CSRs and live FP state; it runs on the private IRQ stack.
#[no_mangle]
extern "C" fn lattice_bl808_dispatch() {
    let trap = hal::interrupt::Trap::current();
    unsafe {
        assert!(!IN_INTERRUPT, "nested M0 interrupt entry unsupported");
        IN_INTERRUPT = true;
        assert!(RUNNING && trap.is_interrupt(), "M0 trap: {:?}", trap);
        match trap.code() {
            hal::interrupt::SOFTWARE => {
                SWITCH_REQUIRED = true;
            }
            hal::interrupt::MTIME => {
                let now = hal::time::now_us().expect("MTIME");
                // Preserve elapsed ticks across flash/masked intervals. Bound each
                // ISR; a still-overdue comparator requests another service turn.
                for _ in 0..64 {
                    if NEXT_TICK > now {
                        break;
                    }
                    NEXT_TICK += TICK_US;
                    SWITCH_REQUIRED |= tasks::xTaskIncrementTick() != pdFALSE;
                }
                hal::time::set_compare_us(NEXT_TICK);
            }
            hal::interrupt::GPIO => input::dispatch(),
            id => {
                let handler = HANDLERS
                    .iter()
                    .flatten()
                    .find(|h| h.source == id)
                    .copied()
                    .expect("unregistered IRQ");
                if matches!(
                    handler.trigger,
                    hal::interrupt::Trigger::Rising | hal::interrupt::Trigger::Falling
                ) {
                    // Common-entry dispatch reads MCAUSE, not MNXTI: entry does
                    // not acknowledge an edge latch. Clear before the callback
                    // so a new edge raised during service remains pending.
                    CLIC.as_mut().unwrap().set_pending(id, false).unwrap();
                }
                (handler.action)();
            }
        }
        if SWITCH_REQUIRED {
            hal::interrupt::set_software_pending(false);
            SWITCH_REQUIRED = false;
            tasks::vTaskSwitchContext();
        }
        assert!(
            IRQ_STACK.0[..32].iter().all(|b| *b == 0xa5),
            "interrupt stack overflow"
        );
        IN_INTERRUPT = false;
    }
}
#[inline(always)]
pub fn portNOP() {
    unsafe {
        asm!("nop", options(nomem, nostack));
    }
}
#[inline(always)]
pub fn portMEMORY_BARRIER() {
    hal::system::barrier();
}
#[cfg(feature = "generate-run-time-stats")]
pub fn portCONFIGURE_TIMER_FOR_RUN_TIME_STATS() {}
#[cfg(feature = "generate-run-time-stats")]
pub fn portGET_RUN_TIME_COUNTER_VALUE() -> u32 {
    hal::time::now_us_low()
}
#[cfg(feature = "tickless-idle")]
pub fn vPortSuppressTicksAndSleep(_: TickType_t) {
    hal::system::wait_for_interrupt();
}
