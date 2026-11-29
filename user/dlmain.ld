/* 动态主程序布局：和普通 Aster 程序同一套地址，只是多了 .dynamic/.rela
 *   0x44400000 代码 + .plt
 *   0x44405000 数据 + .dynamic + .dynsym/.dynstr/.rela.dyn/.got
 */
ENTRY(_start)
SECTIONS
{
    . = 0x44400000;
    .text : {
        KEEP(*(.text.start))
        *(.text .text.*)
        *(.plt .plt.*)
        *(.plt.got .plt.sec)
        *(.rodata .rodata.*)
    }

    . = 0x44405000;
    .data : {
        *(.data .data.*)
        *(.data.rel.ro .data.rel.ro.*)
        *(.got .got.*)
        *(.dynsym)
        *(.dynstr)
        *(.hash)
        *(.gnu.hash)
        *(.rela.dyn)
        *(.rela.plt)
        *(.dynamic)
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
