/* Board fixture only: ROM has established the pinned Ox64 XIP clock profile. */
.section .init,"ax",@progbits
.global _start
.type _start,@function
_start:
    csrci mstatus,8
    .option push
    .option norelax
    la gp,__global_pointer$
    .option pop
    la sp,__boot_stack_top
    li tp,0
    la t0,early_trap
    ori t0,t0,3
    csrw mtvec,t0
    la t0,__ldata
    la t1,__data
    la t2,__edata
1:  bgeu t1,t2,2f
    lw t3,0(t0)
    sw t3,0(t1)
    addi t0,t0,4
    addi t1,t1,4
    j 1b
2:  la t1,__bss
    la t2,__ebss
3:  bgeu t1,t2,4f
    sw zero,0(t1)
    addi t1,t1,4
    j 3b
4:  call boot
    j early_trap
.size _start,.-_start
.balign 64
early_trap:
    csrci mstatus,8
5:  wfi
    j 5b
