/* kboot as a UEFI application: a PIE linked at 0 that tools/elf2efi turns into PE32+. */
ENTRY(_start)

PHDRS {
    text PT_LOAD FLAGS(5);
    data PT_LOAD FLAGS(6);
    dynamic PT_DYNAMIC FLAGS(6);
}

SECTIONS {
    . = 0x1000;
    .text : { *(.text .text.*) } :text
    .rodata : { *(.rodata .rodata.*) } :text
    .dynsym : { *(.dynsym) } :text
    .dynstr : { *(.dynstr) } :text
    .hash : { *(.hash) } :text
    .gnu.hash : { *(.gnu.hash) } :text
    . = ALIGN(4096);
    .data : { *(.data .data.*) *(.got .got.*) *(.got.plt) } :data
    .dynamic : { *(.dynamic) } :data :dynamic
    .rela.dyn : { *(.rela.dyn) *(.rela.*) } :data
    .bss : { *(.bss .bss.*) *(COMMON) } :data
    /DISCARD/ : { *(.eh_frame*) *(.note*) *(.comment) *(.interp) }
}
