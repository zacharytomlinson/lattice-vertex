//! GPIO input ownership and bounded IRQ actions, using only the fixed HAL API.
use super::{hal, CLIC, RUNNING};
use crate::kernel::{state, Edge, Interrupt, Pull};
struct Input {
    pin: hal::gpio::Pin,
    enabled: bool,
    action: fn(),
}
static mut INPUTS: [Option<Input>; 46] = [const { None }; 46];

/// Consume an input. The peripheral qualifies transitions; no previous-level
/// mirror or polling task exists. Inputs arm after scheduler initialization.
pub fn on_edge(mut pin: hal::gpio::Pin, pull: Pull, edge: Edge, action: fn()) -> Interrupt {
    state::atomic(|| unsafe {
        assert!(!RUNNING, "declare inputs before scheduler");
        let index = pin.number() as usize;
        assert!(INPUTS[index].is_none(), "input already bound");
        pin.input(match pull {
            Pull::None => hal::gpio::Pull::None,
            Pull::Up => hal::gpio::Pull::Up,
            Pull::Down => hal::gpio::Pull::Down,
        });
        pin.prepare_edge(match edge {
            Edge::Rising => hal::gpio::Edge::Rising,
            Edge::Falling => hal::gpio::Edge::Falling,
            Edge::Either => hal::gpio::Edge::Both,
        });
        let clic = CLIC.as_mut().expect("initialize port");
        let level = ((1u16 << clic.level_bits()) - 1) as u8;
        clic.configure(
            hal::interrupt::GPIO,
            hal::interrupt::Trigger::LevelHigh,
            level,
        )
        .unwrap();
        INPUTS[index] = Some(Input {
            pin,
            enabled: true,
            action,
        });
        Interrupt::new(index as u8, set, read)
    })
}
fn read(index: u8) -> bool {
    state::atomic(|| unsafe { INPUTS[index as usize].as_ref().unwrap().pin.read() })
}
fn set(index: u8, enabled: bool) {
    state::atomic(|| unsafe {
        let input = INPUTS[index as usize].as_mut().unwrap();
        input.enabled = enabled;
        if enabled && RUNNING {
            input.pin.arm();
        } else {
            input.pin.disarm();
        }
    });
}
pub(super) unsafe fn start(clic: &mut hal::interrupt::Clic) {
    let mut any = false;
    for input in INPUTS.iter_mut().flatten() {
        any = true;
        if input.enabled {
            input.pin.arm();
        }
    }
    if any {
        clic.enable(hal::interrupt::GPIO, true).unwrap();
    }
}
pub(super) fn dispatch() {
    for index in 0..46 {
        let action = unsafe {
            INPUTS[index].as_mut().and_then(|input| {
                if !input.enabled || !input.pin.pending() {
                    return None;
                }
                input.pin.acknowledge();
                Some(input.action)
            })
        };
        if let Some(action) = action {
            action();
        }
    }
}
