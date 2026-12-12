/* SPDX-License-Identifier: MIT
 * E907 common-entry task switching. Derived from the kernel's RV32/C6 port.
 * Non-nesting handlers use a private stack; every task retains its own frame.
 */
.section .text.lattice_bl808_context,"ax",@progbits
.option push
.option arch, +f
.global lattice_bl808_configure_stack
.type lattice_bl808_configure_stack,@function
lattice_bl808_configure_stack:
    /* MEXSTATUS.SPUSHEN/SPSWAPEN belong to the hardware ipush/ipop context
     * model. Disable both before using our software frames and private stack;
     * otherwise interrupt/MRET stack exchange can use inherited MSCRATCH.
     * Preserve reset, sleep and exception controls in all other bits. */
    lui t0,0x30
    csrc 0x7e1,t0
    csrr a0,0x7e1
    and a0,a0,t0
    ret
.size lattice_bl808_configure_stack,.-lattice_bl808_configure_stack

.global lattice_bl808_configure_fetch
.type lattice_bl808_configure_fetch,@function
lattice_bl808_configure_fetch:
    /* Own instruction fetch for the software port. BootROM cache state is not
     * a scheduling guarantee. Synchronize stale instruction lines before/after
     * enabling MHCR.IE; preserve every data-cache and prediction control. */
    fence rw,rw
    fence.i
    csrsi 0x7c1,1
    fence.i
    csrr a0,0x7c1
    andi a0,a0,1
    ret
.size lattice_bl808_configure_fetch,.-lattice_bl808_configure_fetch
.balign 64
.global lattice_bl808_trap
.type lattice_bl808_trap,@function
lattice_bl808_trap:
    addi sp,sp,-288
    sw ra,0(sp)
    sw gp,8(sp)
    sw tp,12(sp)
    sw t0,16(sp)
    sw t1,20(sp)
    sw t2,24(sp)
    sw s0,28(sp)
    sw s1,32(sp)
    sw a0,36(sp)
    sw a1,40(sp)
    sw a2,44(sp)
    sw a3,48(sp)
    sw a4,52(sp)
    sw a5,56(sp)
    sw a6,60(sp)
    sw a7,64(sp)
    sw s2,68(sp)
    sw s3,72(sp)
    sw s4,76(sp)
    sw s5,80(sp)
    sw s6,84(sp)
    sw s7,88(sp)
    sw s8,92(sp)
    sw s9,96(sp)
    sw s10,100(sp)
    sw s11,104(sp)
    sw t3,108(sp)
    sw t4,112(sp)
    sw t5,116(sp)
    sw t6,120(sp)
    addi t0,sp,288
    sw t0,4(sp)
    csrr t0,mepc
    sw t0,124(sp)
    csrr t0,mstatus
    sw t0,128(sp)
    csrr t1,mcause
    sw t1,132(sp)
    csrr t1,0x7c0
    sw t1,136(sp)
    li t1,0x6000
    and t0,t0,t1
    beqz t0,1f
    addi a0,sp,144
    call bl808_fp_save
1:  li t0,0x2000
    csrs mstatus,t0
    la t0,pxCurrentTCB
    lw t0,0(t0)
    beqz t0,2f
    sw sp,0(t0)
2:  la sp,lattice_bl808_irq_stack_top
    call lattice_bl808_dispatch
    j lattice_bl808_restore
.size lattice_bl808_trap,.-lattice_bl808_trap

.global lattice_bl808_restore
.type lattice_bl808_restore,@function
lattice_bl808_restore:
    la t0,pxCurrentTCB
    lw t0,0(t0)
    lw sp,0(t0)
    lw t0,128(sp)
    li t1,0x6000
    and t0,t0,t1
    beqz t0,3f
    li t0,0x2000
    csrs mstatus,t0
    addi a0,sp,144
    call bl808_fp_restore
3:  lw t0,124(sp)
    csrw mepc,t0
    lw t0,132(sp)
    csrw mcause,t0
    lw t0,136(sp)
    csrw 0x7c0,t0
    lw t0,128(sp)
    andi t0,t0,-9
    csrw mstatus,t0
    lw ra,0(sp)
    lw gp,8(sp)
    lw tp,12(sp)
    lw t0,16(sp)
    lw t1,20(sp)
    lw t2,24(sp)
    lw s0,28(sp)
    lw s1,32(sp)
    lw a0,36(sp)
    lw a1,40(sp)
    lw a2,44(sp)
    lw a3,48(sp)
    lw a4,52(sp)
    lw a5,56(sp)
    lw a6,60(sp)
    lw a7,64(sp)
    lw s2,68(sp)
    lw s3,72(sp)
    lw s4,76(sp)
    lw s5,80(sp)
    lw s6,84(sp)
    lw s7,88(sp)
    lw s8,92(sp)
    lw s9,96(sp)
    lw s10,100(sp)
    lw s11,104(sp)
    lw t3,108(sp)
    lw t4,112(sp)
    lw t5,116(sp)
    lw t6,120(sp)
    addi sp,sp,288
    mret
.size lattice_bl808_restore,.-lattice_bl808_restore
.option pop
