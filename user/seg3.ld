ENTRY(_start)

/* v1.0.10 多段 ELF 测试：故意切成三个 PT_LOAD
   .text  -> 0x44400000（代码，1 页）
   .data  -> 0x44405000（数据，1 页）
   .far   -> 0x44408000（只读常量，12 KiB，跨 3 页；中间隔一页，迫使链接器切出第三段）
   旧的"最多 2 段"装载器会直接拒；文件也被顶到 16 KiB 以上，
   旧的 16 KiB 静态读缓冲会读不全。 */
SECTIONS
{
    . = 0x44400000;

    .text : {
        KEEP(*(.text.start))
        *(.text .text.*)
    }

    . = 0x44405000;

    .data : {
        *(.data .data.*)
    }

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }

    . = 0x44408000;

    .far : {
        *(.far)
    }

    /DISCARD/ : {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
    }
}
