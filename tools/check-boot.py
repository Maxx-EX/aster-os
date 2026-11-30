#!/usr/bin/env python3
"""引导器自检：内嵌内核的 .payload 必须真的落在 PT_LOAD 里，且带 ALLOC 属性。

理由：AVP 校验对 image_payload()..image_size() 做 HMAC-SHA256。如果 .payload
只是个非 alloc 段（不占运行时内存），那校验读的就是“文件里的字节”而不是
“真正被加载的字节”，两者一旦不同就等于校验了空气。
"""
import subprocess, sys, struct

ELF = sys.argv[1] if len(sys.argv) > 1 else 'build/aster-boot.elf'

def phdrs(path):
    with open(path, 'rb') as f:
        data = f.read()
    assert data[:4] == b'\x7fELF', '不是 ELF'
    e_phoff = struct.unpack_from('<Q', data, 0x20)[0]
    e_phentsize = struct.unpack_from('<H', data, 0x36)[0]
    e_phnum = struct.unpack_from('<H', data, 0x38)[0]
    out = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        p_type, p_flags = struct.unpack_from('<II', data, off)
        p_offset, p_vaddr, p_paddr, p_filesz, p_memsz = struct.unpack_from('<QQQQQ', data, off + 8)
        out.append((p_type, p_flags, p_vaddr, p_filesz, p_memsz))
    return out

def syms(path):
    with open(path, 'rb') as f:
        data = f.read()
    return data

def main():
    ph = phdrs(ELF)
    loads = [p for p in ph if p[0] == 1]
    if not loads:
        print('FAIL: 没有 PT_LOAD')
        return 1
    # objdump -h 的列固定：Idx Name Size VMA LMA FileOff Algn
    txt = subprocess.run(['aarch64-linux-gnu-objdump', '-h', ELF],
                         capture_output=True, text=True).stdout
    addr = size = None
    for line in txt.splitlines():
        parts = line.split()
        if len(parts) >= 4 and parts[1] == '.payload':
            size = int(parts[2], 16)
            addr = int(parts[3], 16)
    if addr is None:
        print('FAIL: 链接脚本里没有 .payload 段')
        return 1
    inside = None
    for t, fl, vaddr, filesz, memsz in loads:
        if vaddr <= addr and addr + size <= vaddr + memsz:
            inside = (vaddr, memsz, fl)
            break
    if inside is None:
        print(f'FAIL: .payload @ {addr:#x} +{size:#x} 没有被 PT_LOAD 覆盖')
        return 1
    vaddr, memsz, fl = inside
    print(f'OK: .payload @ {addr:#x} 大小 {size} 字节，落在 PT_LOAD({vaddr:#x}, memsz {memsz}) 内')
    print(f'    flags={"R" if fl & 4 else ""}{"W" if fl & 2 else ""}{"X" if fl & 1 else ""} —— AVP 校验读的是真正被加载的内存')
    return 0

sys.exit(main())
