OUTPUT_ARCH(riscv)
ENTRY(_start)
MEMORY {
    /* BFNP prefix occupies physical 0..0x1000. Preserve the D0 slot at 1 MiB. */
    XIP (rx) : ORIGIN = 0x58000000, LENGTH = 0xff000
    OCRAM (rw) : ORIGIN = 0x22020000, LENGTH = 56K
    CAPTURE (rw) : ORIGIN = 0x2202e000, LENGTH = 4K
    RAMCODE (rx) : ORIGIN = 0x22038000, LENGTH = 4K
}
SECTIONS {
    .text : { KEEP(*(.init)) *(.text .text.*) } > XIP
    .rodata : { *(.rodata .rodata.* .srodata .srodata.*) } > XIP
    .data : ALIGN(16) {
        __data = .; *(.data .data.*)
        PROVIDE(__global_pointer$ = . + 0x800);
        *(.sdata .sdata.*) . = ALIGN(4); __edata = .;
    } > OCRAM AT> XIP
    __ldata = LOADADDR(.data);
    .bss (NOLOAD) : ALIGN(16) {
        __bss = .; *(.sbss .sbss.* .bss .bss.* COMMON)
        . = ALIGN(4); __ebss = .;
    } > OCRAM
    .capture (NOLOAD) : ALIGN(16) {
        __capture = .; KEEP(*(.noinit.capture)) __capture_end = .;
    } > CAPTURE
    .flash_ram : ALIGN(64) {
        __flash_ram = .; KEEP(*(.bl808.flash.ram.vector))
        KEEP(*(.bl808.flash.ram)) . = ALIGN(4); __flash_ram_end = .;
    } > RAMCODE AT> XIP
    __flash_lma = LOADADDR(.flash_ram);
    __boot_stack_top = 0x22030000;
    __boot_stack_bottom = __boot_stack_top - 4096;
    ASSERT(__ebss <= ORIGIN(CAPTURE), "OCRAM overlaps retained capture")
    ASSERT(__capture_end <= __boot_stack_bottom, "capture overlaps boot stack")
    /DISCARD/ : { *(.eh_frame* .comment) }
}
