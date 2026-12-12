# BL808 M0 kernel qualification

This maintained Ox64 fixture runs the real scheduler, task notifications, timers,
context switch and port input IRQ dispatch. It does not exercise WLAN/INC or claim
appliance/network readiness. No device is flashed by the build script.

## Current evidence

The scratch-enabled image SHA-256
`1db40cca046db35e70edd427517e442f07bc97bba8c2e222787ecca73e55305f`
passes all startup scheduler checks and scratch erase/program/readback at
`0xfff000`. MHCR changes from `0x0000103e` to `0x0000103f`, confirming instruction
caching was disabled on entry. Each worker advances approximately 3.9 million
iterations per 1,000 ticks; counters continue through tick 124075 after the flash
operation with zero failures. Explicit instruction-cache setup resolves the
observed startup starvation with unchanged priorities and 400 ms watchdog.
The earlier logging-only diagnosis was incomplete. An explicit watchdog reset on
this cache-enabled image reports `ResetCause::Watchdog`, reapplies stack/cache
configuration, passes every startup check and resumes both workers through tick
4016 with zero failures. The CPU/peripheral bring-up checklist is complete across
the runs below; hardware evidence remains specific to these images and this board.

The user-supplied Ox64 capture for `kernel.bin` SHA-256
`496f5b7dcfeddaf900d6ec50ce1cb9dcd0404eaed7a744ebd79212448a3b10c8`
passes IRQ wakeup, nested interrupt masks, task preemption, integer/FP canaries,
software timers, timed task wakeup and masked-interval tick catch-up. Both worker
counters and the timer callback count advance through tick 151277 with zero reported
failures. The stack-mode readback confirms inherited MEXSTATUS `0x00030010` becomes
`0x00000010`; task stack/interrupt-level assertions pass. The read-only flash command
returns `Ok(())` for the partition at `0xfff000`, exercising the SRAM command path
and return to XIP. The explicit `R` command produces a watchdog reset, reports
`ResetCause::Watchdog`, repeats all scheduler checks and resumes advancing worker
and timer counters. GPIO loopback reports both inputs high, masked counts `(2, 0)`
and rearmed counts `(4, 2)` with `pass=true`; subsequent worker/timer counters keep
advancing with zero failures. These earlier GPIO/watchdog results precede explicit
instruction-cache setup. This evidence does not establish radio or OTA.
Qualified and failed images are preserved in the external lab.

## Offline build

Install `riscv32imafc-unknown-none-elf` and `llvm-tools-preview` for your Rust
toolchain. The first fetch needs access to the pinned HAL and lattice-ir Git
dependencies. GNU `nm`, Python 3 and the Rust LLVM objdump are used for auditing.

```sh
cd /home/ty/PersonalCode/lattice-vertex/src/port/bl808/tests
cargo fetch --locked
bash build.sh
```

Subsequent builds use `--offline --locked`. Outputs are `images/kernel.elf` and
`images/kernel.bin`. The latter includes the 4 KiB BFNP ROM header and is flashed
at physical offset zero. The packer verifies the fixed board profile, ELF ABI,
load addresses, CRC, payload SHA and sector-rounded footprint. The ELF audit checks
the linked integer/FP frame, interrupt alignment and detached flash code branches.
It does not emulate CLIC, MRET, FPU or peripheral behavior.

The fixture reserves uncached OCRAM `0x22020000..0x2202e000` for data/task stacks,
528 bytes at `0x2202e000` for retained failure capture, and a 4 KiB boot stack at
`0x2202f000..0x22030000`. Flash command code/vector live at `0x22038000..0x22039000`
in WRAM, copied before scheduling. No PSRAM, heap, WLAN DMA or D0/LP execution is
used. The pinned ROM profile supplies a 40 MHz crystal and 320 MHz M0 timer source.
The package must end below physical `0x100000`, preserving the D0 slot. This is a
qualification layout, not a protected-storage or OTA design.

## Physical procedure

Use the established HAL/Ox64 programming setup: DevCube **BL808 → IOT → Single
Download**, file `images/kernel.bin`, address **0x0**, at or below **460800 baud**.
Use range programming, not whole-chip erase. This replaces the M0 test image;
keep its prior image available. Boot with BOOT released. Application UART0 is
**GPIO14 TX / GPIO15 RX, 460800 8N1**, with common ground and 3.3 V signaling.

```sh
picocom -b 460800 /dev/ttyUSB0
```

1. **Boot/context:** require `BOOT`, `RESET cause=...`, `CPU stack mode`,
   `CPU instruction cache`, `START`, then
   `TASK reporter`, `TASK worker`, `PASS IRQ wake`, `PASS tick delivery`,
   `PASS timed delay`, and
   `PASS scheduler: IRQ wake, nested masks, preemption, integer/FP, timers, tick catch-up`.
   The test pends an otherwise unused CLIC edge source, checks masking and a
   higher-priority task wake, and runs two equal-priority assembly loops without
   voluntary yields. Their integer/FP values and FCSR differ. An 80 ms masked
   interval must produce at least 80 elapsed kernel ticks afterward.
   The bounded tick-delivery check runs without blocking a task. Its
   failure report includes MINTSTATUS, trap CSRs, CLIC timer IP/IE/ATTR/CTL and
   MTIME/compare words, distinguishing interrupt delivery from delayed-task wakeup.
   `CPU stack mode` reports inherited and configured MEXSTATUS; bits 16/17 must
   be clear after configuration. Task entry, timer callbacks and resumed reporter
   execution check that the live SP is within the task's assigned stack and the
   current interrupt level is zero. Completed clock/delay phases refresh the
   watchdog before the next check; a stuck phase still resets.
   The cache line reports inherited/configured MHCR; bit zero must be set after
   configuration, with the remaining bits preserved. Record the incoming value
   rather than assuming the previous boot stage left instruction caching enabled.
2. **Sustained switching:** capture at least 60 consecutive one-second `KERNEL`
   lines. Both worker counts and deadline count must advance, with `failures=0`,
   no `FAIL`, reboot, or stopped output. Compare tick elapsed time with the host
   capture duration. This is a smoke check, not a measured worst-case bound.
3. **GPIO (optional jumper):** power off. Connect GPIO18 to GPIO16 and GPIO17
   through separate series resistors, using the board's confirmed pinout. Power
   on and send `G`. Require `levels=(true, true) masked=(2, 0) rearmed=(4, 2) pass=true`.
   Input 17 is disabled for the first rise/fall pair, then enabled. No jumper is
   needed for scheduler, timer, flash or watchdog checks. This directly drives a
   HAL pin for loopback; it does not prove the missing mapped-output abstraction.
4. **Read-only flash:** send `F`. Require `write=false result=Ok(())`, followed by
   advancing kernel status. This verifies the expected EF 60 18 16 MiB part,
   kernel-to-SRAM flash handoff and return. `Profile`, `WrongJedec` or `RamCode`
   is a failed prerequisite; do not work around it by bypassing the HAL.
5. **Watchdog reset:** send `R`. Require `RESET watchdog 100ms`, a fresh boot,
   `cause=Watchdog` and another scheduler PASS. A different cause needs investigation
   of ROM latch clearing versus another reset source. Normal operation feeds a
   400 ms crystal-clock watchdog from the reporter, not from the tick ISR.

For optional destructive flash qualification, reserve a 4 KiB sector at or above
`0xf00000` in the board's flash map. The build guarantees this does not overlap
the M0 package, which ends below `0x100000`. It cannot establish whether older
firmware or a filesystem owns that space. On a dedicated bring-up board whose old
contents are disposable, explicitly assign the chosen sector to this fixture.
If old contents must survive, first read/back up the flash with the established
programmer and check the actual installed layout; bundled example partition files
are not evidence of that board's layout. Blank bytes alone do not prove a region
is unallocated. `F` reads 300 bytes and reports read success, not sector ownership.

For a board where `0xfff000` has been assigned to this test:

```sh
cd /home/ty/PersonalCode/lattice-vertex/src/port/bl808/tests
BL808_FLASH_SCRATCH=0xfff000 bash build.sh
```

Flash `images/kernel-scratch.bin` and send `W`. It erases exactly that sector,
checks the erase, writes 300 pattern bytes from offset 123 across page boundaries,
and verifies readback. Require `write=true result=Ok(())` and continued advancing
status/canaries. The pattern remains in that sector. A reset/stall is a failed
trial; the 400 ms watchdog also bounds a stuck detached operation. The default
image refuses `W`. Neither example address nor a successfully built scratch image
is authorization to erase an occupied sector.

Retain UART logs outside the repository with image hash, board identity and wiring.
Boot success, context preservation, GPIO edges, flash operation and RF delivery
are separate observations; this fixture provides no RF evidence.

## Watchdog failure capture

The fixture installs a small assembly trampoline ahead of the unchanged kernel
trap entry. It saves/restores its three scratch registers, records the interrupted
PC, cause, task pointer, SP, MSTATUS, cycle counter, MTVAL and MINTSTATUS, then
forwards to the kernel. There are no calls, UART writes or HAL register accesses
in this capture path. The last 16 entries are retained in a NOLOAD region, outside
startup's BSS clear. The first synchronous exception freezes the ring so recursive
faults cannot erase it. This code is not linked into production firmware.

After a watchdog reset during qualification, the next boot prints `TRACE` records
before reinitializing the capture. Collect one complete reset cycle, including
`TRACE`, `TASKS` and any `PASS`/`FAIL` lines, with that image's ELF. The
first boot can report capture unavailable; warm-reset SRAM retention is validated
by a marker and must not be assumed after a cold power cycle or ROM overwrite.
An intentional `R` after qualification passes does not dump ordinary history.

Phase numbers locate the active check: 1 reporter waiting; 2 worker IRQ request;
3 tick-delivery check; 4 25-tick delay; 5 post-delay assertions; 6 masked tick-debt
interval; 7 catch-up delay; 8 post-catch-up assertions; 9 ordinary reporting.
`TASKS` maps the fixture task pointers. Decode recorded PCs against the matching
ELF, for example `addr2line -f -C -e images/kernel.elf 0xRECORDED_PC`.
