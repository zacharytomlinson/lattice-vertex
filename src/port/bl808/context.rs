//! E907 task frame shared with context.S. All offsets are in bytes.
#[repr(C, align(16))]
pub(super) struct Frame {
    pub registers: [u32; 31], // x1..x31; x2 is restored by the frame pop.
    pub pc: u32,
    pub status: u32,
    pub cause: u32,
    pub extended_status: u32,
    padding: u32,
    pub fp: [u32; 36], // HAL FpContext: f0..f31, fcsr, padding.
}
impl Frame {
    pub fn initial(
        entry: u32,
        argument: u32,
        returned: u32,
        gp: u32,
        tp: u32,
        mxstatus: u32,
    ) -> Self {
        let mut frame = Self {
            registers: [0; 31],
            pc: entry,
            status: 0x3880,
            // Synthetic MSIP return: interrupt=1, MINHV=0, MPP=M, MPIE=1,
            // MPIL=0. A zero cause describes an exception return and can leave
            // the task at the interrupt level that first selected it.
            cause: 0xb800_0003,
            extended_status: mxstatus,
            padding: 0,
            fp: [0; 36],
        };
        frame.registers[0] = returned;
        frame.registers[2] = gp;
        frame.registers[3] = tp;
        frame.registers[9] = argument;
        frame
    }
}
const _: () = assert!(core::mem::size_of::<Frame>() == 288);
const _: () = assert!(core::mem::offset_of!(Frame, pc) == 124);
const _: () = assert!(core::mem::offset_of!(Frame, status) == 128);
const _: () = assert!(core::mem::offset_of!(Frame, cause) == 132);
const _: () = assert!(core::mem::offset_of!(Frame, extended_status) == 136);
const _: () = assert!(core::mem::offset_of!(Frame, fp) == 144);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_abi() {
        for (entry, argument, gp, tp) in [(0x58001000, 0, 7, 8), (0x58002000, u32::MAX, 0, 0)] {
            let f = Frame::initial(entry, argument, 0x58003000, gp, tp, 0x408000);
            assert_eq!(
                (
                    f.pc,
                    f.registers[0],
                    f.registers[2],
                    f.registers[3],
                    f.registers[9]
                ),
                (entry, 0x58003000, gp, tp, argument)
            );
            assert_eq!(f.status & 8, 0); // Do not unmask before MRET.
            assert_eq!(f.status & 0x7880, 0x3880); // MPP, MPIE, FS initial.
            assert_eq!(f.cause, 0xb800_0003); // Interrupt return to level zero.
            assert_eq!((f.cause >> 28) & 3, (f.status >> 11) & 3);
            assert_eq!((f.cause >> 27) & 1, (f.status >> 7) & 1);
            assert!(f.fp.iter().all(|v| *v == 0));
        }
    }
}
