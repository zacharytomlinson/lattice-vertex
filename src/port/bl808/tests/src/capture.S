/* Qualification-only watchdog breadcrumbs. No calls or UART in trap context. */
.section .noinit.capture,"aw",@nobits
.balign 16
.global boot_capture
boot_capture:
    .space 528 /* magic, completed count, task phase, frozen; 16 x 8 words */

.section .text.capture_entry,"ax",@progbits
.balign 64
.global capture_entry
.type capture_entry,@function
capture_entry:
    addi sp,sp,-16
    sw t0,0(sp)
    sw t1,4(sp)
    sw t2,8(sp)
    la t0,boot_capture
    lw t1,12(t0)
    bnez t1,2f
    lw t1,4(t0)
    andi t1,t1,15
    slli t1,t1,5
    addi t2,t0,16
    add t2,t2,t1
    csrr t1,mcause
    sw t1,0(t2)
    csrr t1,mepc
    sw t1,4(t2)
    la t1,pxCurrentTCB
    lw t1,0(t1)
    sw t1,8(t2)
    addi t1,sp,16
    sw t1,12(t2)
    csrr t1,mstatus
    sw t1,16(t2)
    rdcycle t1
    sw t1,20(t2)
    csrr t1,mtval
    sw t1,24(t2)
    csrr t1,0x346
    sw t1,28(t2)
    fence w,w
    lw t1,4(t0)
    addi t1,t1,1
    sw t1,4(t0)
    /* Retain the first exception even if handling it encounters another fault. */
    csrr t1,mcause
    bltz t1,2f
    li t1,1
    sw t1,12(t0)
2:  lw t0,0(sp)
    lw t1,4(sp)
    lw t2,8(sp)
    addi sp,sp,16
    j lattice_bl808_trap
.size capture_entry,.-capture_entry
