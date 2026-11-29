/* 共享库布局（固定地址，不做 ASLR）
 *   0x44425000  .text + .rodata      （EL0 只读可执行）
 *   0x44428000  .data / .dynamic / .dynsym / .dynstr / .rela.dyn / .got
 */
SECTIONS
{
    . = 0x00000000;
    .text : {
        *(.text .text.*)
        *(.plt .plt.*)
        *(.rodata .rodata.*)
    }

    . = 0x00003000;
    .data : {
        *(.data .data.*)
        *(.data.rel.ro .data.rel.ro.*)
        *(.got .got.*)
        *(.got.plt)
        *(.dynsym)
        *(.dynstr)
        *(.hash)
        *(.gnu.hash)
        *(.rela.dyn)
        *(.rela.plt)
        *(.dynamic)
    }
    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }
    /DISCARD/ : {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
        *(.interp)
    }
}
