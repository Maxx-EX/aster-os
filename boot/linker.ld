/* Aster Boot — 链接脚本
 * QEMU virt 的 RAM 起始于 0x40000000，QEMU 的 -kernel 会把 ELF 载入到这里。
 * 我们把自己放在 0x40080000，避开 QEMU 放在 0x40000000 的少量保留区。
 */
ENTRY(_start)

/* 加载基址：QEMU virt 为 0x40080000；树莓派构建时由 Makefile 用 sed 替换 */
SECTIONS
{
    . = 0x40080000;

    .text : {
        KEEP(*(.text.boot))
        *(.text .text.*)
    }

    .rodata : {
        *(.rodata .rodata.*)
    }

    /* 内核镜像以二进制块的形式内嵌在引导器里。
       校验系统在运行时对这个区间做 HMAC-SHA256。 */
    . = ALIGN(4096);
    .payload : {
        __payload_start = .;
        KEEP(*(.payload))
        __payload_end = .;
    }

    /* 段间 4 KiB 对齐：为 MMU 按页给权限（只读/可写分离）铺路 */
    . = ALIGN(4096);
    .data : {
        *(.data .data.*)
        /* C 代码里的 GOT/PLT 引用兜底：位置相关的 .got 也要落进这里 */
        *(.got .got.plt)
        *(.igot .igot.plt)
        *(.data.rel.ro .data.rel.ro.*)
    }

    . = ALIGN(4096);
    __bss_start = .;
    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }
    . = ALIGN(16);
    __bss_end = .;

    . = ALIGN(4096);
    __stack_bottom = .;
    /* 32 KiB 引导栈：栈顶必须留在 ASTER_KERNEL_ADDR(0x40400000) 以下，
       否则内核从盘上载入时会覆盖栈帧（曾导致栈上的 inode 变成内核指令字）。 */
    . = . + 0x8000;
    __stack_top = .;

    /DISCARD/ : {
        *(.comment)
        *(.note*)
        *(.eh_frame*)
    }
}
