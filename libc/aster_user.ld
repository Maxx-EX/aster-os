/* Aster 用户 ELF 布局（AsterLibc 程序专用）
 *   代码页 0x44400000：.text + .rodata（R|X，一页 4 KiB —— 内核 P4-2 的口径）
 *   数据区 0x44405000 起：.data + .bss + 堆（内核 data VMA 自动补页到 0x44425000）
 * 必须用 -z max-page-size=0x1000，否则 ld 会按 64 KiB 对齐把数据段推到 VMA 外。
 */
ENTRY(_start)

SECTIONS
{
    . = 0x44400000;

    .text : {
        KEEP(*(.text.start))
        *(.text .text.*)
        *(.rodata .rodata.*)
        *(.rodata1)
    }

    . = 0x44405000;
    .data : {
        *(.data .data.*)
        *(.bss .bss.*)
        *(COMMON)
    }

    . = ALIGN(16);
    __heap_start = .;
    __heap_end = 0x44425000;

    /DISCARD/ : {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
    }
}
