/* kboot core for BIOS: a flat binary loaded at 0x10000 by stage 2.
   The first quad is the entry point, so stage 2 needs no symbol table. */
ENTRY(_start)

SECTIONS {
    . = 0x10000;
    .header : { QUAD(_start) QUAD(__kboot_end) }
    .text : { *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .data : { *(.data .data.*) *(.got .got.*) *(.bss .bss.*) *(COMMON) }
    __kboot_end = .;
    /DISCARD/ : { *(.eh_frame*) *(.note*) *(.comment) }
}
