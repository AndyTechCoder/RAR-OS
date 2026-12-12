/* Original application layout. Keep headers resident, code RX and data RW. */
ENTRY(_start)
PHDRS {
    headers PT_PHDR PHDRS FLAGS(4);
    constants PT_LOAD FILEHDR PHDRS FLAGS(4);
    code PT_LOAD FLAGS(5);
    state PT_LOAD FLAGS(6);
    stack PT_GNU_STACK FLAGS(6);
}
SECTIONS {
    . = 0x400000 + SIZEOF_HEADERS;
    .rodata : { *(.rodata .rodata.*) } :constants
    . = ALIGN(4096);
    .text : { KEEP(*(.text.entry)) *(.text .text.*) } :code
    . = ALIGN(4096);
    .data : { *(.data .data.*) } :state
    .bss (NOLOAD) : { *(.bss .bss.*) } :state
    /DISCARD/ : { *(.comment) *(.eh_frame*) *(.note.GNU-stack) }
}
