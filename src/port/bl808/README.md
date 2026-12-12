# BL808 M0 port

`port-bl808` selects the single-hart E907 machine-mode port, targeting
`riscv32imafc-unknown-none-elf` (RV32IMAF+C, ILP32F). D0 and LP remain quiescent.
The native [HAL](https://github.com/zacharytomlinson/bl808-hal) is pinned to
`b44206137983e1d6fb6101ee6f8c5e42c1ce4329`, without its WLAN feature. It is an
unchanged dependency. Scheduler/context checks, continued task progress, GPIO input
loopback, flash read and explicit watchdog reboot pass on Ox64. The cache-enabled
scratch build also passes erase/program/readback and warm watchdog reboot. Exact
coverage is recorded with the [maintained fixture](tests/README.md#current-evidence).

## CPU and peripheral ownership

Firmware supplies its reset entry, memory layout and existing boot clock profile,
then calls unsafe `bl808::initialize(BootClocks)`. Initialization masks interrupts,
disables hardware interrupt stack push/swap, installs a common CLIC entry, enables
E907/FP state and instruction caching, and claims MTIME/MTIMECMP and
the CLIC. It does not invent or change a crystal/core clock configuration. Create
ordinary kernel tasks and call `lattice_vertex::start_scheduler`.

| Boundary | Implementation |
| --- | --- |
| Task context | 288-byte, 16-byte-aligned frame: x1–x31, MEPC, MSTATUS, MCAUSE, MXSTATUS, all 32 FP registers and FCSR |
| Initial task | Synthetic MSIP interrupt return (MCAUSE `0xb8000003`), MPIL zero, machine privilege, interrupts enabled by MRET, zeroed FP state; GP/TP inherited from boot; returning traps |
| Hardware stack mode | Clear and verify MEXSTATUS.SPUSHEN/SPSWAPEN (bits 16/17); software frames and the private IRQ stack must not mix with inherited hardware stack exchange |
| Instruction fetch | Synchronize with FENCE.I, set MHCR.IE, synchronize again and verify readback; preserve data-cache/prediction controls and the uncached SRAM/DMA layout |
| IRQ execution | Common entry saves task context, switches to a private 4 KiB stack, dispatches, then restores the selected task |
| Critical sections | Nested MIE masking preserves the outer prior mask; a masked task is not reported as an ISR |
| Scheduling | Existing task lists, priorities, FIFO/time slicing and notification semantics; MSIP requests a deferred switch |
| Time | HAL's coherent 1 MHz MTIME supplies `kernel::monotonic_ms`; absolute 1 ms tick deadlines |
| Tick debt | At most 64 elapsed ticks processed per IRQ; an overdue compare retriggers until caught up. Flash elapsed time is not added twice |
| GPIO input | `on_edge(Pin, Pull, Edge, fn())` consumes the pin and returns the existing `kernel::Interrupt`; hardware qualifies changes, no polling or previous-level mirror |
| Other IRQs | `on_interrupt` registers up to eight bounded callbacks before scheduling; port clears CLIC edge latches before callbacks, while HAL peripheral owners acknowledge peripheral conditions. `pend_interrupt` supports registered edge sources |
| Flash | HAL `Flash` implements `embedded_storage::nor_flash`; caller supplies a non-executing partition and relocates its RAM island before claim |
| Watchdog | HAL Timer0 watchdog remains explicitly owned by the board/application; no feed task or automatic reset policy is added |

IRQ handlers are **non-nesting**, with MIE off. GPIO uses the highest implemented
CLIC level; software switching uses level zero and MTIME level one. Priority orders
pending interrupts, but does not preempt a running handler. Callbacks must remain
bounded and use FromISR interfaces. They must not re-enable interrupts, block or
perform flash operations. The interrupt stack has a checked guard; stack sizing
still requires measurement with real callbacks. BL808's minimum task allocation
is 512 words, accounting for its full context frame and Rust stack use.

The CPU port owns MEXSTATUS stack-mode selection, independently of the unchanged
HAL's peripheral initialization. The [BL808 SDK software-context setup](https://github.com/sipeed/M1s_BL808_SDK/blob/main/components/platform/soc/bl808/startup_bl808/evb/src/startup_bl606p.c)
also clears these two bits. Other MEXSTATUS controls are preserved. MSCRATCH is
not a task-stack owner in this port; inherited BootROM scratch pointers must not
participate in interrupt entry or MRET.

Instruction-cache setup belongs to this CPU port, alongside the context and trap
controls. It must be established before the 1 kHz scheduler starts, not inherited
implicitly from a preceding image. The fixed HAL still owns peripherals and its
RAM-resident flash operation; its instruction synchronization remains in force.
Physical readback confirms MHCR.IE was initially clear; explicitly enabling it
resolves the scratch build's startup starvation. The fixture then passes scheduler
and flash-write checks with continued worker/timer progress. This establishes the
tested workload, not a worst-case response-time bound for arbitrary callbacks.

New task frames must describe an **interrupt return**, not an exception return.
The BL808 trace showed a task retaining the software IRQ's level `0x0f` when its
initial MCAUSE was zero. The same gating is explicit in T-Head's published
[E906 trap logic](https://github.com/T-head-Semi/opene906/blob/c5b878958e73e0b8f324a8132943f184a7831c07/E906_RTL_FACTORY/gen_rtl/cp0/rtl/pa_cp0_trap_csr.v#L798):
MRET restores MPIL to the current level only for an interrupt return. The initial
frame sets INTERRUPT, machine MPP, MPIE and software-interrupt code 3, with MPIL
and MINHV clear. Restored frames retain their captured cause. The fixture checks
actual task execution is at interrupt level zero as well as within its stack.

Common-entry dispatch reads MCAUSE directly and does not claim through MNXTI.
Consequently it explicitly clears registered edge-source pending latches before
calling the callback. Leaving one pending would continuously retrigger it; clearing
afterward could discard an edge raised during the callback. Level sources retain
their peripheral-specific acknowledgement. See the [CLIC interrupt claim rules](https://github.com/pulp-platform/clic/blob/master/doc/clic.adoc).

MTIME keeps running during masked/flash intervals; task deadlines are serviced
after CPU execution resumes. This preserves elapsed time, not response latency
during an erase. `tickless-idle` currently uses WFI with the normal tick enabled;
there is no tick-suppression implementation. MTIME is boot-local, not civil time.

For XIP flash operations, all other cores/DMA/XIP users must be quiescent. Link and
copy `.bl808.flash.ram.vector` and `.bl808.flash.ram` to executable uncached SRAM
and synchronize instruction fetch. HAL switches MTVEC to that SRAM vector while
XIP is detached, restoring the kernel vector before unmasking. A stuck flash
transaction can park in SRAM; watchdog policy must account for that. The maintained
fixture demonstrates the layout, not a product bootloader or OTA partition scheme.

## Fixed-HAL gap

The existing kernel `output()` abstraction binds an authoritative output register
to `State::mapped(RegisterField)`. HAL `gpio::Pin::read()` reads INPUT_VALUE;
`Pin::output()` does not enable the input buffer. The output latch and its register
binding are private. Consequently this port does **not** implement `output()`.
It needs a HAL contract exposing the owned output latch/register binding, including
the writable mask and atomic update semantics. No input readback, software shadow,
or raw-MMIO bypass substitutes for that contract. GPIO input interrupts are available.

## Separate transport work

No INC or WLAN backend is implemented. In particular, there is no BL808
`RadioPeripheral`, `kernel::start`, formation, discovery, addressed delivery or OTA
over radio. The existing appliance/deferred-work startup is attached to peer
startup; it is not silently replaced by a second local startup path in this port.
The shared RTOS/task/timer/synchronization kernel is what the qualification runs.

Before connecting WLAN, address these existing owners explicitly:

- `kernel/radio/task.rs` owns the resident task and completion/wakeup path. It
  currently consumes C6/Nordic `RadioPeripheral` futures. HAL MAC engine submission,
  DMA ownership, completion and receive processing are task-context operations;
  the fixed public API exposes polling for completion/receive, but no MAC IRQ
  arm/status/acknowledgement or wake-registration contract. That specific HAL gap
  must be resolved before preserving interrupt-driven network wakeups, without
  moving engine processing into an ISR or adding a polling loop.
- `kernel/radio/{mod,mac}.rs` assumes 125-byte 802.15.4 frames, PAN/EUI-64 headers,
  DSN, ACK format, CSMA symbols and retry timing. WLAN frame/address/FCS/ACK handling
  belongs in its own link adapter; do not wrap WLAN bytes in a fake 802.15.4 radio.
- Peer discovery/channel selection and wire fragmentation currently inherit the
  802.15.4 channel/MTU assumptions. Establish the WLAN link identity, channel and
  usable payload boundary before changing those owners. Retain the existing
  message semantics and Unique/Temporal/Complete admission policies above it.
- DMA reservations, WRAM partitioning, IRQ delivery, security/key ownership and
  the optional PHY archive need a concrete board integration. None is a reason
  to modify the fixed HAL in this CPU port.
- Protected storage and OTA need an approved BL808 image/staging/configuration
  layout and boot selection/recovery contract. A working `NorFlash` driver alone
  does not establish those policies.

See [qualification](tests/README.md) for reproducible builds, images and physical
acceptance checks. The C6/Nordic network implementations are unchanged.
