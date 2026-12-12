# Lattice vertex implementation direction

[ARCHITECTURE.md](ARCHITECTURE.md) owns intended semantics,
[PROGRAM_DESIGN.md](PROGRAM_DESIGN.md) owns the circuit migration plan,
and [AGENTS.md](../AGENTS.md) owns development discipline. This file is the current
implementation map and work order, not another protocol specification or run diary.

## Current baseline

**Maintained activation and carried context are implemented in software on the
shared C6/Nordic kernel.** Local changes resume their own fragment; selected output
changes propagate downstream without a backward trip to the head. LPD predicates,
branches, arithmetic and authored calls are unchanged. Selected two-board validation
passed. Local record dispatch remains; the firmware state/event interface now supports immediate mutations and
bounded deferred work, awaiting physical qualification before appliance integration or LLVM native lowering. Hardware-offload research remains separate.

| Area | Current implementation | Boundary / next use |
| --- | --- | --- |
| RTOS and CPU ports | FreeRTOS-derived tasks, interrupts, timers and synchronization on C6/Nordic; BL808 M0 has scheduler/context, GPIO input, watchdog, flash-write and cache-enabled warm-reboot evidence | CPU/peripheral bring-up complete; mapped GPIO output and WLAN integration remain separate |
| Appliance surface | Compile-time names exposed on demand, concrete State values, automatic field/event registration, ordinary native methods and optional IR metadata | Exercise the first interface in real appliance firmware; names do not change durable bindings or compatibility fingerprints |
| State changes | Authoritative RAM/register fields; atomic mutation followed by nonblocking capture | Both ports provide GPIO output/edge bindings and immediate validated command dispatch; selected GPIO/radio checks passed, hard timing bounds remain unproved |
| Program installation | Protected persistence, validation, local computation sharing, paired connections, removal and reconstruction | Reuse ownership; LPD v1 retained; LPG v5 adds typed settings; no new logic grammar |
| Program execution | Retained per-connection inputs/output, direct local reevaluation, sequenced HIGH/LOW updates and native-call argument tracking | Both chip directions checked; replace local record dispatch with LLVM-generated native code |
| Time/solar | Commissioned UTC/location/civil rules, deadlines, peer reacquisition and a public boot-local clock shared with firmware acquisition | Reuse local sources; deadline events resume the affected local connection |
| Peer/radio | Formation, discovery, adjacency, addressed forwarding, MAC ACK/retry and protected receive queues | Reuse; addressed signals reuse delivery; active heartbeat remains deferred |
| IR availability | Explicit optional models; discovery advertises absent/incomplete/declared-complete without extra frame bytes | Nucleus can skip incomplete declarations; native controls do not require IR |
| Observation delivery | Best-effort exposed-value broadcasts plus reliable addressed connection updates | Retained input acceptance is independent of the bounded notice cache |
| Receive policies | Shared Channel<Definition, Policies, Storage>; control/state-notice freshness and indexed program/firmware reception | Retained connection inputs use Unique + Temporal; relay-notice storage remains bounded |
| Manual continuous control | Pinned paths, compact argument messages, latest-target preparation and feedback | Reuse where applicable; its coalescing policy is not automatically circuit policy |
| Native execution | Bounded immediate typed calls, kernel setters/toggles and deferred responses; native workers removed | Validate physical IRQ/command latency on both ports |
| Deferred work and timers | One dispatcher replaces the state task; priority/FIFO work, one-shot/rearming timers and queued-callback cancellation | Register commits are atomic; callbacks are interruptible. Timings still require qualification |
| Storage and updates | One flash owner; protected programs/time/settings; coalesced commitment; signed OTA; factory-XIAO and bare nRF flash profiles | Bare-board profile has host/build checks; its physical provisioning remains unqualified |
| Host and retained state | Optional USB attachment; firmware-bound history helper | USB is not an ordinary appliance requirement; automation-authored history stays deferred |
| Hardware circuit backend | Not implemented on either chipset | Separate investigation of complete signal paths, including RF; isolated predicate offload is not end-to-end proof |

Prior C6/Nordic hardware evidence covers the former traversal engine, shared-fragment reclamation,
time reacquisition, interrupt-driven acquisition, compact manual control and OTA.
The radio fixes also passed back-to-back native calls and reads in both directions.
These runs used software-backed appliance states; they do not prove a physical
circuit backend, arbitrary RF delivery, or hard response-time bounds. Evidence and
maintained procedures belong beside their components.

Incoming LPD fragments remain capped at **512 bytes**; the current resident
arena is **8 KiB**. These are implementation limits, not per-circuit allocations or
the retained execution byte arena. Staged component installation for a genuinely
larger fragment is still deferred. The removed callback-fragment prototype remains
archived outside the repository and must not become a substitute for compiled circuits.

## Implementation map

Solid arrows are current relationships. Dashed arrows are planned relationships.
Native target lowering is the stage after maintained software connections and
occurs **before activation**. The compiler belongs in a separate lattice-ir crate;
the native artifact/call ABI remains to specify. Existing module names identify
ownership, not a commitment to retain the old representation.

```mermaid
flowchart TB
    firmware["Appliance firmware: state, operations and device controllers"]
    appliance["surface / Appliance: name, declared fields, methods and optional IR"]
    state_events["kernel/state + appliance/changes: state data, registration and captured work"]
    changes["kernel/change: registered observations"]
    work["kernel/work: bounded dispatch and timed invocations"]
    program["program: current LPD/LPG loader, sharing and paired connections"]
    circuit["program/execution + evaluation: retained inputs and local evaluation"]
    native["surface / appliance: immediate typed mutations"]
    peer["kernel/peer + radio: discovery, delivery, MAC and fixed buffers"]
    control["peer/control + forwarding: manual bound streams"]
    time["kernel/time: commissioned context and local deadlines"]
    storage["kernel/storage: protected configuration and flash ownership"]
    update["kernel/update: signed whole-image updates"]
    ports["C6 / nRF52840: CPU, radio, flash, boot and peripheral ownership"]
    bl808["BL808 M0: CPU/CLIC/FP, MTIME and input IRQs; fixed native HAL"]
    rtos["Inherited RTOS: tasks, notifications and timers"]
    host["Optional host endpoint / lattice-tools client"]
    channels["radio/channel: shared Unique, Temporal and Complete policies"]
    tablet["Tablet: user-authored graph"]
    nucleus["Nucleus: FSPS/synthesized program"]
    compiler["lattice-ir LLVM backend crate (planned)"]
    hardware["Complete hardware signal paths: separate investigation"]

    firmware --> appliance
    firmware -->|private controller events| work
    appliance --> state_events
    state_events --> work
    work --> changes
    changes -->|observation broadcasts| peer
    changes -->|affected local connections| circuit
    peer --> program
    program --> storage
    program --> appliance
    circuit --> program
    circuit <-->|addressed signals| peer
    circuit --> native
    native --> appliance
    native -->|completion| peer
    time -->|local deadline changes| circuit
    time --> ports
    peer -->|time reference| time
    host <--> peer
    peer <--> control
    control --> native
    peer --> ports
    peer --> update
    update --> storage
    update --> ports
    update -.->|select retained stock| ports
    ports --> storage
    ports --> rtos
    bl808 --> rtos
    time --> bl808
    work --> rtos
    ports -->|qualified IRQ actions| native
    peer -->|validated commands| native
    state_events -->|dirty settings| storage
    storage -->|startup restoration| state_events
    peer -->|after restoration: device setup| appliance
    peer --> rtos

    firmware -.-> compiler
    tablet -.-> compiler
    nucleus -.-> compiler
    hardware -.-> compiler
    compiler -.->|native local computation| circuit
    peer -->|decoded definition / storage binding| channels
    channels -->|accepted connection inputs| circuit
    channels -->|accepted control updates| control
    channels -->|indexed fragment bytes| program
    channels -->|indexed header / image bytes| update
    circuit -.->|resource binding and setup| ports
    ports -.-> hardware
    hardware -.->|qualified signals and physical tasks| circuit

    classDef planned stroke-dasharray: 5 5;
    class compiler,hardware planned;
```

The signal path has replaced upstream/forward visits. Existing local arithmetic
and record dispatch remain the explicit intermediate backend. LLVM-generated
computation will replace that dispatch while retaining input/output ownership and
propagation. Kernel code owns installation, resources and networking. Appliance
firmware uses kernel primitives for its device behavior without implementing a
graph evaluator or message construction. The state/event interface stays
with the existing surface/appliance owners; it does not add a second runtime.

## Next implementation milestone

**BL808 CPU/peripheral bring-up is complete for the tested Ox64 fixture.** The pinned
native HAL remains unchanged. Ox64 scheduler/context checks, continued task progress,
GPIO input loopback, read-only flash and explicit watchdog reboot pass;
explicit instruction-cache setup resolves scratch-build startup starvation and
erase/program/readback and warm watchdog reboot pass with continued scheduler
progress and zero reported failures. The
[port notes](../src/port/bl808/README.md) own the context/flash contracts, the exact
missing GPIO output-latch binding, and separate WLAN transport work. No INC,
802.15.4-over-WLAN adapter, peer startup or product OTA layout is implied.
The [physical procedure](../src/port/bl808/tests/README.md) distinguishes scheduler,
GPIO, flash and watchdog evidence. Existing C6/Nordic behavior remains unchanged.

**Complete the kernel contract before changing appliance firmware.**

The kernel implementation now includes authoritative RAM/MMIO state, immediate
bounded native operations, port-owned input edges, IRQ command dispatch, prioritized
deferred work/timers, and automatic nonvolatile settings through the existing store.
Host properties and both MCU release builds are checked. The relay now consumes
the public boundary; diffuser acquisition/controller code and a configured custom-board
image now build. The diffuser contains only power/intensity; installation wiring
connects the separate COMP/PPI/TIMER detector to a private cycling policy. Period
selection uses the last completed window, relative delivery error and an
intensity-dependent spacing score, with bounded preparation steps. Cycle events
reuse the prepared result. Direct power writes leave scheduled work intact; only
intensity persists. CT commissioning and physical board validation remain open.
An optional post-restoration startup action provides explicit ordering for device
acquisition before kernel input IRQs and RF formation; host properties and both
MCU builds pass. Physical acquisition with this hook is not yet qualified.
The [component guide](../src/kernel/appliance/README.md) owns the API and limitations.

**Next: appliance integration.**
Selected GPIO loopback, reciprocal native commands, deferred publication, compact
control and settings restoration after application replacement and full power loss
passed on both ports. Restoration replayed no native calls and preserved saved
program records. A complete OTA cycle was not repeated. The IRQ path preserves older
buffered-message order; callbacks must remain bounded. Do not claim a hard latency
bound or physical relay behavior from host tests or build success. Flash stalls remain
a hardware constraint, even though background storage yields between bounded steps.

After kernel readiness, integrate relay/dimmer and fan/diffuser using the
[consumer exercise](PROGRAM_DESIGN.md#appliance-integration-exercise), then prune
unused machinery. FreeRTOS remains a replaceable implementation substrate; no
scheduler replacement is required by this work. LLVM/native lowering follows
this boundary work. Broadcast appliance deltas and addressed circuit signals
retain their distinct responsibilities.

Execution reuses one 4 KiB arena for retained values and working extents, with
explicit metadata bounds and declaration-based admission. Local compaction keeps
released byte ranges reusable. [The component notes](../src/kernel/program/README.md#storage-and-capacity)
own the exact limits and wire layout. LPD v1 remains unchanged; LPG v5 adds typed settings alongside protected program/time
configuration; execution tags 10–13 are retired in favor of
addressed signal tag 30. No deployed-automation compatibility runtime exists.

LVT v8 carries IR availability; LSF v4 carries optional models and an appliance-name
trailer. Host envelopes remain v4. Surface readers need v4 support; compatibility
fingerprints remain the canonical v3 definitions, independent of the name.

Incoming activation is LOW and volatile. Only enabled heads originate initial
activation; local changes elsewhere resume against current upstream inputs.
No neighbor snapshot/query or forced reannouncement was added. Retained HIGH
persists between changes; the active heartbeat remains deferred.

The shared LLVM backend will live beside the core definitions in lattice-ir,
as a separate crate used by tablet compilation and nucleus. Only nucleus runs
synthesis. The following stage must settle target entry ABI, executable placement,
relocation and authorized native bindings before implementation. The compiler
does not participate in ongoing evaluation. Hardware investigation
does not block native-code work.

## Boundaries of this work

- The inherited RTOS, reliable MAC handling, protected storage, OTA and normal peer
  discovery remain useful. No new scheduler, transport stack or radio tuning is implied.
- Software-maintained activation is the immediate target; CPU-independent sustained
  continuity is a separate hardware goal. Do not claim the former proves the latter.
- Reboot reconstructs definitions and enabled heads, not old activation. General
  replacement/cutover and active-path failure detection remain separate work.
- The getter fallback has been removed. State access is for explicit reads;
  device qualification/acquisition belongs to the source, and captured events drive changes.
- Manual continuous-control coalescing remains explicit. A duplicate circuit update
  and a distinct accepted target transition are different things.
- Tickless completion, hardware cryptography and experimental RF-range work are
  separate priorities. C6 TX remains 20 dBm; never scan the laptop Wi-Fi.
- Optional USB debugging/host-companion support is not production appliance work.
  Measure the actual release role when reporting RAM, image or CPU costs.

## Shelly testing: next boot/storage work

The selected direction is a [locally retained, selectable stock backup](FIRMWARE_UPDATES.md#selectable-shelly-stock-backup-planned).
Boot selection and protected placement are not implemented. Inspect one Shelly's
complete stock image and flash map before changing the C6 backend's two-slot layout.
The Wi-Fi recovery-image proposal is deferred.

## Deferred work

An end-to-end heartbeat while a circuit is active follows the software activation
validation: periodic head-to-tail continuity traffic and a correlated pong, not a
continuous stream or a repeated native invocation. Each DAG performs a discrete
mutation; a sunset-on/midnight-off schedule contains two DAGs. LOW does not issue
the opposite action. Interval, local expiry and recovery handling remain open in
the implementation plan. Until implemented, retained HIGH can outlive an isolated
upstream failure; the current shared-power bench tolerates that limitation.

Independent kernel OTA remains slated after functional program installation and
execution. It must eventually preserve an existing appliance binary through a
stable binary interface. It is not a prerequisite for the current kernel work or
for preserving local configuration through combined-image updates.

## Component references and evidence

| Owner | Documentation |
| --- | --- |
| Peer formation and maintained discovery checks | [peer/TESTING.md](../src/kernel/peer/TESTING.md) |
| Adjacent links and guided traversal | [peer/LINKS.md](../src/kernel/peer/LINKS.md) |
| Mathematical surface encoding/read path | [peer/EXPOSURE.md](../src/kernel/peer/EXPOSURE.md) |
| Firmware-facing state/event primitives | [appliance/README.md](../src/kernel/appliance/README.md) |
| Native calls, current-state reads and delta propagation | [peer/INVOCATION.md](../src/kernel/peer/INVOCATION.md) |
| Numeric wire types and marginal communication cost | [peer/wire/README.md](../src/kernel/peer/wire/README.md) |
| Continuous scalar intent and feedback | [control/README.md](../src/kernel/peer/control/README.md) |
| Host attachment | [peer/host/README.md](../src/kernel/peer/host/README.md) |
| Image transfer and activation | [FIRMWARE_UPDATES.md](FIRMWARE_UPDATES.md) |
| Local time, solar and commissioning | [time/README.md](../src/kernel/time/README.md) |
| Resident records and program installation | [program/README.md](../src/kernel/program/README.md) |
| Flash regions and committed configuration | [storage/README.md](../src/kernel/storage/README.md) |
| Build/upload and maintained hardware checks | [port/TESTING.md](../src/port/TESTING.md) |

Both MCU targets have kernel/peer builds and selected hardware evidence for native
calls, observed state and update lifecycle behavior. Those checks do not establish
all multi-hop paths, physical appliance convergence
or loss-free RF. Test commands and their scope belong beside the owners above.
RF range/PHY investigation remains parked; historical captures and pre-cleanup
source snapshots are archived outside the repository.
