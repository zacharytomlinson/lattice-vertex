.section .text.register_loop,"ax",@progbits
.option push
.option arch,+f
.global register_loop
.type register_loop,@function
/* a0 counter, a1 failure, a2 distinct bit pattern; never calls or yields. */
register_loop:
    mv s0,a2
    mv t6,a2
    fmv.w.x f0,a2
    fmv.w.x f8,a2
    fmv.w.x f31,a2
    andi a3,a2,31
    fscsr a3
1:  bne s0,a2,2f
    bne t6,a2,2f
    fmv.x.w t0,f0
    bne t0,a2,2f
    fmv.x.w t0,f8
    bne t0,a2,2f
    fmv.x.w t0,f31
    bne t0,a2,2f
    frcsr t0
    bne t0,a3,2f
    lw t0,0(a0)
    addi t0,t0,1
    sw t0,0(a0)
    j 1b
2:  li t0,1
    sw t0,0(a1)
    j 2b
.size register_loop,.-register_loop
.global interrupt_fp_clobber
.type interrupt_fp_clobber,@function
/* Exercise caller-saved FP state across an interrupt, preserving the C ABI. */
interrupt_fp_clobber:
    fmv.w.x f0,zero
    fmv.w.x f31,zero
    fscsr zero
    ret
.size interrupt_fp_clobber,.-interrupt_fp_clobber
.option pop
