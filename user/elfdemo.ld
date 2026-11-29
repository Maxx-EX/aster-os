ENTRY(_start)

/* 两段布局：代码页只读可执行，数据页可写不可执行 —— 加载器按 p_flags 分页装 */
SECTIONS
{
    . = 0x44400000;

    .text : {
        KEEP(*(.text.start))
        *(.text .text.*)
    }

    . = 0x44402000;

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
