ENTRY(_start)

/* 多页数据段测试用：代码 1 页，数据段 .bss 跨 3 页（12 KiB）。
   加载器必须按 p_memsz 把 3 页都映射好并清零。 */
SECTIONS
{
    . = 0x44400000;

    .text : {
        KEEP(*(.text.start))
        *(.text .text.*)
    }

    . = 0x44405000;

    .data : {
        *(.rodata .rodata.*)
        *(.data .data.*)
    }

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }

    /DISCARD/ : {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
    }
}
