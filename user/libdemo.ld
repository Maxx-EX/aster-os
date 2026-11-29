/* 共享库固定在库区：代码 0x4442_5000，数据 0x4442_8000
 * 不用默认 -shared 布局（默认会按 64 KiB 页对齐，把 .dynamic 推到 0x4443_6000 去）
 */
SECTIONS
{
  . = 0x44425000 ;
  .text : { *(.text .text.*) *(.plt .plt.*) }
  . = ALIGN(8) ;
  .rodata : { *(.rodata .rodata.*) }

  . = 0x44428000 ;
  .data : { *(.data .data.*) *(.got .got.*) *(.got.plt .got.plt.*) }
  .bss : { *(.bss .bss.*) *(COMMON) }
  .dynamic : { *(.dynamic) }

  /DISCARD/ : { *(.comment) *(.note .note.*) *(.eh_frame .eh_frame_hdr) }
}
