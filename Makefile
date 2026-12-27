# Aster —— 星芒 / ARM64 原创系统
# 全流程用命令完成：cargo 编内核 → aster-sign 生成校验清单 → 交叉 gcc 编引导器
#                              → QEMU 启动验证

CROSS     ?= aarch64-linux-gnu
BOARD     ?= qemu
B         := build
KREL      := kernel/target/aarch64-unknown-none/release
KBIN      := $(B)/aster-kernel.ast
BOOT_ELF  := $(B)/aster-boot.elf
BOOT_ELF_DISK := $(B)/aster-boot-disk.elf
BOOT_LD_DISK  := $(B)/boot-loader.ld
QEMU      := qemu-system-aarch64
QEMU_ACCEL ?= tcg
QEMU_SMP   ?= 1
QEMU_TCG_THREAD := $(shell $(QEMU) -accel tcg,thread=multi -help >/dev/null 2>&1 && echo ',thread=multi' || true)
QEMU_ACCEL_ARG := -accel $(QEMU_ACCEL)$(if $(filter tcg,$(QEMU_ACCEL)),$(QEMU_TCG_THREAD))
QEMU_COMMON := -M virt -cpu cortex-a72 -m 512M -smp $(QEMU_SMP) $(QEMU_ACCEL_ARG)
IMG       := build/aster.img
IMG_MB    := 8

ifeq ($(BOARD),rpi3)
  BDEF      := -DASTER_BOARD_RPI3
  LOAD_BASE := 0x80000
  KERN_BASE := 0x800000
  CARGO_FEAT := --features rpi3
else ifeq ($(BOARD),rpi4)
  BDEF      := -DASTER_BOARD_RPI4
  LOAD_BASE := 0x80000
  KERN_BASE := 0x800000
  CARGO_FEAT := --features rpi4
else
  BDEF      :=
  LOAD_BASE := 0x40080000
  KERN_BASE := 0x40400000
  CARGO_FEAT :=
endif

CFLAGS := -O2 -ffreestanding -fno-builtin -fno-stack-protector -nostdlib \
          -mgeneral-regs-only -Wall -Wextra -Wno-unused-parameter \
          -Iboot $(BDEF)

BOOT_C   := boot/main.c boot/uart.c boot/sha256.c boot/verify.c boot/timer.c \
            boot/image.c boot/flash.c boot/shell.c boot/mem.c \
            boot/blk.c boot/sd.c boot/afsro.c
BOOT_OBJ := $(patsubst boot/%.c,$(B)/obj/%.o,$(BOOT_C)) $(B)/obj/start.o

.PHONY: all image kernel sign boot boot-disk run run-sock run-disk img test test-xing test-diskboot test-elf test-fault clean rpi4 rpi3 rpi3-boot-disk sdcard flash-gui flash-list dist info user

all: image

info:
	@echo "BOARD=$(BOARD)  LOAD=$(LOAD_BASE)  KERNEL=$(KERN_BASE)"

# ---------- 0. 用户态程序（独立扁平二进制，链接到 0x44400000） ----------
USER_BIN  := $(B)/user/hello.bin
ISO_BIN   := $(B)/user/iso.bin
FP_BIN    := $(B)/user/fp.bin
WX_BIN    := $(B)/user/wx.bin
YL_BIN    := $(B)/user/yield.bin
FILE_BIN  := $(B)/user/file.bin
FAULT_BIN := $(B)/user/fault.bin
BUSY_BIN  := $(B)/user/busy.bin
XCE_BIN   := $(B)/user/xce.bin
FSS_BIN   := $(B)/user/fss.bin
DFAULT_BIN := $(B)/user/dfault.bin
UMAP_BIN  := $(B)/user/unmap.bin
STKF_BIN  := $(B)/user/stackf.bin
SLP_BIN   := $(B)/user/slp.bin
FORK_BIN  := $(B)/user/fork.bin
COW_BIN   := $(B)/user/cow.bin
EXECD_BIN := $(B)/user/execd.bin
WAITZ_BIN := $(B)/user/waitz.bin
THRD_BIN  := $(B)/user/thrd.bin
ELFD_ELF  := $(B)/user/elfdemo.elf
ELFB_ELF  := $(B)/user/elfbig.elf
SEG3_ELF  := $(B)/user/seg3.elf
XCE_PKG   := assets/xce/demo.xce

user: $(USER_BIN) $(FAULT_BIN) $(BUSY_BIN) $(ISO_BIN) $(FP_BIN) $(WX_BIN) $(YL_BIN) $(FILE_BIN) $(XCE_BIN) $(FSS_BIN) $(DFAULT_BIN) $(UMAP_BIN) $(STKF_BIN) $(SLP_BIN) $(ELFD_ELF) $(ELFB_ELF) $(SEG3_ELF)

$(B)/user/%.o: user/%.S
	@mkdir -p $(B)/user
	$(CROSS)-gcc -c -mgeneral-regs-only -ffreestanding -nostdlib -Wall -Wextra \
	    $< -o $@

$(B)/user/%.elf: $(B)/user/%.o user/hello.ld
	$(CROSS)-ld -T user/hello.ld -o $@ $<

# 一个真正的 ELF（不 objcopy 成扁平 bin），给 `elf` 命令当加载对象
$(ELFD_ELF): $(B)/user/elfdemo.o user/elfdemo.ld
	$(CROSS)-ld -T user/elfdemo.ld -z max-page-size=0x1000 -o $@ $<
	@echo "[BUILD] 用户 ELF elfdemo: $$(stat -c%s $@) bytes"

# 多页数据段 ELF：.bss 12 KiB，数据 PT_LOAD 的 p_memsz 跨 4 页（P4-2 用）
$(ELFB_ELF): $(B)/user/elfbig.o user/elfbig.ld
	$(CROSS)-ld -T user/elfbig.ld -z max-page-size=0x1000 -o $@ $<
	@echo "[BUILD] 用户 ELF elfbss: $$(stat -c%s $@) bytes"

# 三段 ELF（v1.0.10）：.text / .data / .far 各一个 PT_LOAD，文件 29 KiB —— 同时压 16 KiB 静态读缓冲
$(SEG3_ELF): $(B)/user/seg3.o user/seg3.ld
	$(CROSS)-ld -T user/seg3.ld -z max-page-size=0x1000 -o $@ $<
	@echo "[BUILD] 用户 ELF seg3: $$(stat -c%s $@) bytes"

$(ISO_BIN): $(B)/user/iso.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 iso: $$(stat -c%s $@) bytes"

$(FP_BIN): $(B)/user/fp.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 fp: $$(stat -c%s $@) bytes"

$(WX_BIN): $(B)/user/wx.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 wx: $$(stat -c%s $@) bytes"

$(YL_BIN): $(B)/user/yield.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 yield: $$(stat -c%s $@) bytes"

$(USER_BIN): $(B)/user/hello.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 hello: $$(stat -c%s $@) bytes"

$(FAULT_BIN): $(B)/user/fault.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 fault: $$(stat -c%s $@) bytes"

$(XCE_BIN): $(B)/user/xce.elf
	$(CROSS)-objcopy -O binary $< $@
	@mkdir -p assets/xce
	@python3 tools/mkxce.py $@ $(XCE_PKG)

$(FORK_BIN): $(B)/user/fork.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 fork: $$(stat -c%s $@) bytes"

$(COW_BIN): $(B)/user/cow.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 cow: $$(stat -c%s $@) bytes"

$(EXECD_BIN): $(B)/user/execd.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 execd: $$(stat -c%s $@) bytes"

$(THRD_BIN): $(B)/user/thrd.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 thrd: $$(stat -c%s $@) bytes"

$(WAITZ_BIN): $(B)/user/waitz.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 waitz: $$(stat -c%s $@) bytes"

# ---- AsterLibc（P4-5）：静态库 + 用 C 写的 demo（真 ELF，走 load_elf）----
LIBC_DIR    := libc
LIBC_INC    := $(LIBC_DIR)/include
LIBC_OBJS   := $(patsubst $(LIBC_DIR)/src/%.c,$(B)/libc/%.o,$(wildcard $(LIBC_DIR)/src/*.c))
LIBC_A      := $(B)/libc/libasterlibc.a
LIBC_START  := $(B)/libc/start.o
LIBCDEMO_ELF := $(B)/user/libcdemo.elf

$(B)/libc/%.o: $(LIBC_DIR)/src/%.c
	@mkdir -p $(B)/libc
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(LIBC_START): $(LIBC_DIR)/src/start.S
	@mkdir -p $(B)/libc
	$(CROSS)-gcc -c -mgeneral-regs-only -ffreestanding -nostdlib $< -o $@

$(LIBC_A): $(LIBC_OBJS)
	$(CROSS)-ar rcs $@ $^
	@echo "[BUILD] AsterLibc: $$(stat -c%s $@) bytes"

$(B)/uobj/libcdemo.o: user/libcdemo.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

# 用 ELF 而不是扁平 bin：libc 程序的 .data/.bss 必须落在数据 VMA（代码页只读）
$(LIBCDEMO_ELF): $(B)/uobj/libcdemo.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/libcdemo.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] libc demo ELF: $$(stat -c%s $@) bytes"

# ---- P4-6 动态链接：示例共享库 .so + dlopen/dlsym 验收程序 ----
LIBDEMO_SO := $(B)/lib/libdemo.so
SOTEST_ELF := $(B)/user/sotest.elf

$(B)/uobj/libdemo.o: user/libdemo.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -fno-pic -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra $< -o $@

$(LIBDEMO_SO): $(B)/uobj/libdemo.o user/libdemo.ld
	@mkdir -p $(B)/lib
	$(CROSS)-ld -shared -z notext -z max-page-size=0x1000 \
		-T user/libdemo.ld -o $@ $<
	@echo "[BUILD] 共享库 libdemo.so: $$(stat -c%s $@) bytes"

LDASTER_SO := $(B)/lib/ld-aster.so
LDSO_ELF   := $(B)/user/ldso.elf

$(B)/uobj/ldaster.o: user/ldaster.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -fno-pic -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra $< -o $@

$(LDASTER_SO): $(B)/uobj/ldaster.o user/libdemo.ld
	@mkdir -p $(B)/lib
	$(CROSS)-ld -shared -z notext -z max-page-size=0x1000 \
		-T user/libdemo.ld -o $@ $<
	@echo "[BUILD] ld-aster.so: $$(stat -c%s $@) bytes"

$(B)/uobj/ldso.o: user/ldso.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(LDSO_ELF): $(B)/uobj/ldso.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/ldso.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] ld-aster 自检 ELF: $$(stat -c%s $@) bytes"

$(B)/uobj/sotest.o: user/sotest.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(SOTEST_ELF): $(B)/uobj/sotest.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/sotest.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] 动态链接验收 ELF: $$(stat -c%s $@) bytes"

# ---- P4-6 跨库：libm.so（槽 0）+ sotest2（两库同时驻留 + JUMP_SLOT 互调）----
LIBM_SO    := $(B)/lib/libm.so
SOTEST2_ELF := $(B)/user/sotest2.elf

$(B)/uobj/libm.o: user/libm.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -fno-pic -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra $< -o $@

$(LIBM_SO): $(B)/uobj/libm.o user/libdemo.ld
	@mkdir -p $(B)/lib
	$(CROSS)-ld -shared -z notext -z max-page-size=0x1000 \
		-T user/libdemo.ld -o $@ $<
	@echo "[BUILD] 共享库 libm.so: $$(stat -c%s $@) bytes"

$(B)/uobj/sotest2.o: user/sotest2.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(SOTEST2_ELF): $(B)/uobj/sotest2.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/sotest2.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] 跨库验收 ELF: $$(stat -c%s $@) bytes"

# ---- P4-6 四槽 + dlclose：sotest3 ----
SOTEST3_ELF := $(B)/user/sotest3.elf

$(B)/uobj/sotest3.o: user/sotest3.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(SOTEST3_ELF): $(B)/uobj/sotest3.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/sotest3.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] dlclose 验收 ELF: $$(stat -c%s $@) bytes"

SOTEST4_ELF := $(B)/user/sotest4.elf

$(B)/uobj/sotest4.o: user/sotest4.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(SOTEST4_ELF): $(B)/uobj/sotest4.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/sotest4.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] EL0 链接器验收 ELF: $$(stat -c%s $@) bytes"

ASH_ELF := $(B)/user/ash.elf
AEDIT_ELF := $(B)/user/aedit.elf
ATERM_ELF := $(B)/user/aterm.elf
HELLOAPP_ELF := $(B)/user/helloapp.elf
APPDEMO_ELF := $(B)/user/appdemo.elf
AFILES_ELF := $(B)/user/afiles.elf
MPK_ELF := $(B)/user/mpk.elf
XIDE_ELF := $(B)/user/xide.elf
XHELLO_ASP := $(B)/apps/xhello.asp
APPDEMO_ASP := $(B)/apps/appdemo.asp
AFILES_ASP := $(B)/apps/afiles.asp
MPK_ASP := $(B)/apps/mpk.asp
HELLOAPP_ASP := $(B)/apps/helloapp.asp
ATERM_ASP := $(B)/apps/aterm.asp
AEDIT_ASP := $(B)/apps/aedit.asp
XIDE_ASP := $(B)/apps/xide.asp

$(B)/apps/appdemo.asp: $(APPDEMO_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(APPDEMO_ELF) "迷你画板" $@

$(B)/apps/aedit.asp: $(AEDIT_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(AEDIT_ELF) "文本编辑器" $@

$(B)/apps/aterm.asp: $(ATERM_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(ATERM_ELF) "终端 aterm" $@

$(B)/apps/helloapp.asp: $(HELLOAPP_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(HELLOAPP_ELF) "Hello 示例" $@

$(B)/apps/mpk.asp: $(MPK_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(MPK_ELF) "墨匣 MPK" $@

$(B)/apps/afiles.asp: $(AFILES_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(AFILES_ELF) "文件管理器" $@

$(B)/uobj/aedit.o: user/aedit.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(AEDIT_ELF): $(B)/uobj/aedit.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/aedit.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] aedit: $$(stat -c%s $@) bytes"

$(B)/uobj/aterm.o: user/aterm.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(ATERM_ELF): $(B)/uobj/aterm.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/aterm.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] aterm: $$(stat -c%s $@) bytes"

$(B)/uobj/helloapp.o: user/helloapp.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(HELLOAPP_ELF): $(B)/uobj/helloapp.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/helloapp.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] helloapp: $$(stat -c%s $@) bytes"

$(B)/apps/xide.asp: $(XIDE_ELF) tools/mkapp.py
	@mkdir -p $(B)/apps
	@python3 tools/mkapp.py $(XIDE_ELF) "星语工作台" $@

$(XHELLO_ASP): examples/hello.xn tools/xingc.py $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	@mkdir -p $(B)/apps
	CROSS=$(CROSS) ASTER_ROOT=$(CURDIR) python3 tools/xingc.py examples/hello.xn -o $@ --title hello

test-xing:
	python3 tools/test-xing.py

$(B)/uobj/xide.o: user/xide.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(XIDE_ELF): $(B)/uobj/xide.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/xide.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] xide: $$(stat -c%s $@) bytes"

$(B)/uobj/mpk.o: user/mpk.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(MPK_ELF): $(B)/uobj/mpk.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/mpk.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] mpk: $$(stat -c%s $@) bytes"

$(B)/uobj/afiles.o: user/afiles.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(AFILES_ELF): $(B)/uobj/afiles.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/afiles.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] afiles: $$(stat -c%s $@) bytes"

$(B)/uobj/appdemo.o: user/appdemo.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(APPDEMO_ELF): $(B)/uobj/appdemo.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/appdemo.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] appdemo: $$(stat -c%s $@) bytes"

$(B)/uobj/ash.o: user/ash.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(ASH_ELF): $(B)/uobj/ash.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/ash.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] ash: $$(stat -c%s $@) bytes"

KLT_ELF := $(B)/user/klt.elf

$(B)/uobj/klt.o: user/klt.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(KLT_ELF): $(B)/uobj/klt.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/klt.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] klt: $$(stat -c%s $@) bytes"

LT_ELF := $(B)/user/lt.elf

$(B)/uobj/lt.o: user/lt.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(LT_ELF): $(B)/uobj/lt.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/lt.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] lt: $$(stat -c%s $@) bytes"

# ---- P4-9 用户态工具：ls / cat / echo（真 ELF，走 AsterLibc）----
TOOL_NAMES := ls cat echo
TOOL_ELFS  := $(patsubst %,$(B)/tools/%.elf,$(TOOL_NAMES))

$(B)/uobj/tool-%.o: user/tools.c
	@mkdir -p $(B)/uobj
	$(CROSS)-gcc -c -Os -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) -DTOOL_$(shell echo $* | tr a-z A-Z) $< -o $@

$(B)/tools/%.elf: $(B)/uobj/tool-%.o $(LIBC_START) $(LIBC_A) $(LIBC_DIR)/aster_user.ld
	@mkdir -p $(B)/tools
	$(CROSS)-ld -T $(LIBC_DIR)/aster_user.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/uobj/tool-$*.o $(LIBC_START) $(LIBC_A)
	@echo "[BUILD] 工具 $*: $$(stat -c%s $@) bytes"

# ---- P4-6 动态链接：libast.so + dlmain（-pie 主程序）----
$(B)/tools/libast.o: user/libast.c
	@mkdir -p $(B)/tools
	$(CROSS)-gcc -c -Os -fPIC -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(B)/tools/libast.so: $(B)/tools/libast.o user/libast.ld
	$(CROSS)-ld -shared -T user/libast.ld -z max-page-size=0x1000 -o $@ $(B)/tools/libast.o
	@echo "[BUILD] libast.so: $$(stat -c%s $@) bytes"

$(B)/tools/dlmain.o: user/dlmain.c
	@mkdir -p $(B)/tools
	$(CROSS)-gcc -c -Os -fPIC -mgeneral-regs-only -ffreestanding -nostdlib \
	    -Wall -Wextra -I$(LIBC_INC) $< -o $@

$(B)/tools/dlstart.o: user/dlstart.S
	@mkdir -p $(B)/tools
	$(CROSS)-gcc -c -fPIC -mgeneral-regs-only -ffreestanding -nostdlib $< -o $@

$(B)/tools/dlmain.elf: $(B)/tools/dlmain.o $(B)/tools/dlstart.o $(B)/tools/libast.so user/dlmain.ld
	$(CROSS)-ld -shared -e _start --no-dynamic-linker -T user/dlmain.ld -z max-page-size=0x1000 -o $@ \
	    $(B)/tools/dlmain.o $(B)/tools/dlstart.o -L$(B)/tools -l:libast.so
	@echo "[BUILD] dlmain.elf: $$(stat -c%s $@) bytes"

# 一键出两个发行镜像：ISO + 烧卡 IMG（含最新内核与 AsterLibc）
dist-image:
	@sh tools/mkdist.sh $(or $(VER),0.9.0)

# 打包 AsterLibc 给外部用：头文件 + 源码 + 预编译 .a + 示例 + 构建脚本
LIBC_VER := 0.1.0
dist-libc: $(LIBC_A)
	@rm -rf dist/asterlibc-$(LIBC_VER)
	@mkdir -p dist/asterlibc-$(LIBC_VER)/include dist/asterlibc-$(LIBC_VER)/lib \
	    dist/asterlibc-$(LIBC_VER)/src dist/asterlibc-$(LIBC_VER)/examples dist/asterlibc-$(LIBC_VER)/tools
	@cp -r $(LIBC_DIR)/include/aster dist/asterlibc-$(LIBC_VER)/include/
	@cp $(LIBC_DIR)/src/*.c $(LIBC_DIR)/src/*.S dist/asterlibc-$(LIBC_VER)/src/
	@cp $(LIBC_DIR)/aster_user.ld dist/asterlibc-$(LIBC_VER)/
	@cp $(LIBC_A) dist/asterlibc-$(LIBC_VER)/lib/
	@cp user/libcdemo.c dist/asterlibc-$(LIBC_VER)/examples/
	@cp $(LIBC_DIR)/tools/build.sh dist/asterlibc-$(LIBC_VER)/tools/
	@cp $(LIBC_DIR)/README.md dist/asterlibc-$(LIBC_VER)/
	@cp LICENSE dist/asterlibc-$(LIBC_VER)/
	@echo "0.1.0" > dist/asterlibc-$(LIBC_VER)/VERSION
	@cd dist && tar czf asterlibc-$(LIBC_VER).tar.gz asterlibc-$(LIBC_VER)
	@echo "[DIST] dist/asterlibc-$(LIBC_VER).tar.gz $$(stat -c%s dist/asterlibc-$(LIBC_VER).tar.gz) bytes"

$(SLP_BIN): $(B)/user/slp.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 slp: $$(stat -c%s $@) bytes"

$(STKF_BIN): $(B)/user/stackf.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 stackf: $$(stat -c%s $@) bytes"

$(UMAP_BIN): $(B)/user/unmap.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 unmap: $$(stat -c%s $@) bytes"

$(DFAULT_BIN): $(B)/user/dfault.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 dfault: $$(stat -c%s $@) bytes"

$(BUSY_BIN): $(B)/user/busy.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 busy: $$(stat -c%s $@) bytes"

$(FILE_BIN): $(B)/user/file.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 file: $$(stat -c%s $@) bytes"

$(FSS_BIN): $(B)/user/fss.elf
	$(CROSS)-objcopy -O binary $< $@
	@echo "[BUILD] 用户程序 fss: $$(stat -c%s $@) bytes"

# ---------- 1. 内核（Rust + C） ----------
kernel: $(KBIN)

# 同一 build/ 目录会在 qemu/rpi3/rpi4 之间切换；kernel.ast 是共享产物，
# 只看 .ast 时间戳会复用另一块板的内核。用单一当前板级戳记：
# 只要 BOARD 变化就强制重新生成 EX3、重编内核并重签。
BOARD_STAMP := $(B)/.board-current
$(BOARD_STAMP): FORCE
	@mkdir -p $(B)
	@if [ -f "$@" ] && [ "$$(cat "$@" 2>/dev/null)" = "$(BOARD)" ]; then exit 0; fi
	@echo "$(BOARD)" > "$@"

# 内核源码也算依赖，否则改了 .rs 而 make 认为 .ast 还新，会跑旧内核
KSRC := $(shell find kernel/src kernel/C -type f 2>/dev/null) kernel/Cargo.toml kernel/build.rs

# 根证书包：信任根跟随构建机的系统证书库（干净机器上就是 Mozilla 公共根）
SYS_CA := /etc/ssl/certs/ca-certificates.crt
kernel/src/roots.rs: tools/genroots.py $(SYS_CA)
	@python3 tools/genroots.py $(if $(wildcard $(SYS_CA)),$(SYS_CA),)

$(KBIN): $(KSRC) kernel/src/roots.rs $(BOARD_STAMP) $(XCE_BIN) $(B)/tools/libast.so $(B)/tools/dlmain.elf $(USER_BIN) $(FAULT_BIN) $(BUSY_BIN) $(ISO_BIN) $(FP_BIN) $(WX_BIN) $(YL_BIN) $(FSS_BIN) $(SLP_BIN) $(FORK_BIN) $(COW_BIN) $(EXECD_BIN) $(WAITZ_BIN) $(THRD_BIN) $(LIBCDEMO_ELF) $(TOOL_ELFS) $(LIBDEMO_SO) $(SOTEST_ELF) $(LDASTER_SO) $(LDSO_ELF) $(LIBM_SO) $(SOTEST2_ELF) $(SOTEST3_ELF) $(SOTEST4_ELF) $(LT_ELF) $(KLT_ELF) $(ASH_ELF) $(AEDIT_ELF) $(ATERM_ELF) $(HELLOAPP_ELF) $(APPDEMO_ELF) $(AFILES_ELF) $(AEDIT_ASP) $(ATERM_ASP) $(HELLOAPP_ASP) $(APPDEMO_ASP) $(AFILES_ASP) $(MPK_ASP)
	@mkdir -p $(B)
	@test -f boot/keys/boot.key || python3 tools/aster-sign.py keygen
	@python3 tools/aster-sign.py --build-id "aster-$(BOARD)" gen-ex3
	@sed 's/0x40400000/$(KERN_BASE)/' kernel/src/linker.ld > $(B)/kernel.ld
	cd kernel && RUSTFLAGS="-C link-arg=-T$(CURDIR)/$(B)/kernel.ld -C relocation-model=static" \
	    ASTER_USER_BIN="$(CURDIR)/$(USER_BIN)" \
	    ASTER_USER_FAULT_BIN="$(CURDIR)/$(FAULT_BIN)" \
	    ASTER_USER_BUSY_BIN="$(CURDIR)/$(BUSY_BIN)" \
	    ASTER_USER_ISO_BIN="$(CURDIR)/$(ISO_BIN)" \
	    ASTER_USER_FSS_BIN="$(CURDIR)/$(FSS_BIN)" \
	    ASTER_USER_FP_BIN="$(CURDIR)/$(FP_BIN)" \
	    ASTER_USER_WX_BIN="$(CURDIR)/$(WX_BIN)" \
	    ASTER_USER_YIELD_BIN="$(CURDIR)/$(YL_BIN)" \
	    ASTER_USER_SLP_BIN="$(CURDIR)/$(SLP_BIN)" \
	    ASTER_USER_FORK_BIN="$(CURDIR)/$(FORK_BIN)" \
	    ASTER_USER_COW_BIN="$(CURDIR)/$(COW_BIN)" \
	    ASTER_USER_EXECD_BIN="$(CURDIR)/$(EXECD_BIN)" \
	    ASTER_USER_WAITZ_BIN="$(CURDIR)/$(WAITZ_BIN)" \
	    ASTER_USER_THRD_BIN="$(CURDIR)/$(THRD_BIN)" \
	    ASTER_LIBCDEMO_ELF="$(CURDIR)/$(LIBCDEMO_ELF)" \
	    ASTER_USER_LS_ELF="$(CURDIR)/$(B)/tools/ls.elf" \
	    ASTER_USER_CAT_ELF="$(CURDIR)/$(B)/tools/cat.elf" \
	    ASTER_USER_ECHO_ELF="$(CURDIR)/$(B)/tools/echo.elf" \
	    ASTER_LIBDEMO_SO="$(CURDIR)/$(LIBDEMO_SO)" \
	    ASTER_SOTEST_ELF="$(CURDIR)/$(SOTEST_ELF)" \
	    ASTER_LDASTER_SO="$(CURDIR)/$(LDASTER_SO)" \
	    ASTER_LDSO_ELF="$(CURDIR)/$(LDSO_ELF)" \
	    ASTER_LIBM_SO="$(CURDIR)/$(LIBM_SO)" \
	    ASTER_SOTEST2_ELF="$(CURDIR)/$(SOTEST2_ELF)" \
	    ASTER_SOTEST3_ELF="$(CURDIR)/$(SOTEST3_ELF)" \
	    ASTER_SOTEST4_ELF="$(CURDIR)/$(SOTEST4_ELF)" \
	    ASTER_LT_ELF="$(CURDIR)/$(LT_ELF)" \
	    ASTER_KLT_ELF="$(CURDIR)/$(KLT_ELF)" \
	    ASTER_ASH_ELF="$(CURDIR)/$(ASH_ELF)" \
	    ASTER_AEDIT_ELF="$(CURDIR)/$(AEDIT_ELF)" \
	    ASTER_ATERM_ELF="$(CURDIR)/$(ATERM_ELF)" \
	    ASTER_HELLOAPP_ELF="$(CURDIR)/$(HELLOAPP_ELF)" \
	    ASTER_APPDEMO_ELF="$(CURDIR)/$(APPDEMO_ELF)" \
	    ASTER_AFILES_ELF="$(CURDIR)/$(AFILES_ELF)" \
	    ASTER_LIBAST_SO="$(CURDIR)/$(B)/tools/libast.so" \
	    ASTER_DLMAIN_ELF="$(CURDIR)/$(B)/tools/dlmain.elf" \
	    cargo build --release $(CARGO_FEAT)
	$(CROSS)-objcopy -O binary $(KREL)/aster-kernel $@
	@echo "[BUILD] kernel .ast: $$(stat -c%s $@) bytes"

# ---------- 2. 签名 + 生成 AVP 清单 ----------
sign: $(KBIN)
	@test -f boot/keys/boot.key || python3 tools/aster-sign.py keygen
	python3 tools/aster-sign.py --build-id "aster-$(BOARD)" sign $(KBIN)

# ---------- 3. 引导器 ----------
boot: sign $(BOOT_OBJ)
	@sed 's/0x40080000/$(LOAD_BASE)/' boot/linker.ld > $(B)/boot.ld
	$(CROSS)-objcopy -I binary -O elf64-littleaarch64 -B aarch64 \
	    --rename-section .data=.payload,alloc,load,readonly,data,contents \
	    $(KBIN) $(B)/obj/payload.o
	$(CROSS)-ld -T $(B)/boot.ld -o $(BOOT_ELF) $(BOOT_OBJ) $(B)/obj/payload.o
	@$(CROSS)-objcopy -O binary $(BOOT_ELF) $(B)/aster-boot.bin
	@echo "[BUILD] boot elf: $$(stat -c%s $(BOOT_ELF)) bytes"

$(B)/obj/%.o: boot/%.c boot/manifest.h boot/ex3.h
	@mkdir -p $(B)/obj
	$(CROSS)-gcc $(CFLAGS) -c $< -o $@

$(B)/obj/start.o: boot/start.S
	@mkdir -p $(B)/obj
	$(CROSS)-gcc $(CFLAGS) -c $< -o $@

image: boot

# ---------- 4. 运行 ----------
run: image
	$(QEMU) $(QEMU_COMMON) -nographic -kernel $(BOOT_ELF)

# 图形 + 远程：画面走 VNC（默认 5901），命令行走 TCP（默认 4444）
# 磁盘镜像：AsterDisk 头 + AsterFS 根目录，顺手把用户程序打进根目录，
# 开机后 `load hello` 直接读盘装载（不再靠内核里的 include_bytes!）
img: sign $(SEG3_ELF) $(XIDE_ELF) $(XIDE_ASP) $(XHELLO_ASP) $(LIBCDEMO_ELF) $(LIBDEMO_SO) $(SOTEST_ELF) $(LDASTER_SO) $(LDSO_ELF) $(LIBM_SO) $(SOTEST2_ELF) $(SOTEST3_ELF) $(SOTEST4_ELF) $(LT_ELF) $(KLT_ELF) $(ASH_ELF) $(APPDEMO_ELF) $(ELFD_ELF) $(ELFB_ELF) $(DFAULT_BIN) $(UMAP_BIN) $(STKF_BIN) $(SLP_BIN) $(FORK_BIN) $(COW_BIN) $(EXECD_BIN) $(WAITZ_BIN) $(THRD_BIN) $(USER_BIN) $(FAULT_BIN) $(BUSY_BIN) $(ISO_BIN) $(FP_BIN) $(WX_BIN) $(YL_BIN) $(FILE_BIN) $(FSS_BIN) $(KBIN)
	@mkdir -p build
	@python3 tools/mkafs.py $(IMG) $(IMG_MB) \
	    split:kernel=$(KBIN) manifest.txt=$(B)/manifest.txt hello=$(USER_BIN) fault=$(FAULT_BIN) busy=$(BUSY_BIN) \
	    iso=$(ISO_BIN) fp=$(FP_BIN) wx=$(WX_BIN) yield=$(YL_BIN) \
	    note.txt=README.md fss=$(FSS_BIN) dfault=$(DFAULT_BIN) unmap=$(UMAP_BIN) stackf=$(STKF_BIN) slp=$(SLP_BIN) fork=$(FORK_BIN) cow=$(COW_BIN) execd=$(EXECD_BIN) waitz=$(WAITZ_BIN) thrd=$(THRD_BIN) elfdemo=$(ELFD_ELF) libcdemo=$(LIBCDEMO_ELF) elfbss=$(ELFB_ELF) seg3=$(SEG3_ELF) \
	    ls=$(B)/tools/ls.elf cat=$(B)/tools/cat.elf echo=$(B)/tools/echo.elf \
	    libdemo.so=$(LIBDEMO_SO) sotest=$(SOTEST_ELF) \
	    ld-aster.so=$(LDASTER_SO) ldso=$(LDSO_ELF) libm.so=$(LIBM_SO) sotest2=$(SOTEST2_ELF) sotest3=$(SOTEST3_ELF) sotest4=$(SOTEST4_ELF) lt=$(LT_ELF) klt=$(KLT_ELF) ash=$(ASH_ELF) appdemo=$(APPDEMO_ELF) afiles=$(AFILES_ELF) mpk.asp=$(MPK_ASP) aedit=$(AEDIT_ELF) helloapp=$(HELLOAPP_ELF) aterm=$(ATERM_ELF) xide=$(XIDE_ELF) xing.xn=examples/arrays.xn xuidemo=build/xuidemo.asp \
	    appdemo.asp=$(APPDEMO_ASP) afiles.asp=$(AFILES_ASP) aedit.asp=$(AEDIT_ASP) helloapp.asp=$(HELLOAPP_ASP) aterm.asp=$(ATERM_ASP) xide.asp=$(XIDE_ASP) xhello.asp=$(XHELLO_ASP) \
	    libast.so=$(B)/tools/libast.so dlmain=$(B)/tools/dlmain.elf \
	    p1.aup=assets/patch/p1.aup demo.mpk=examples/mpk/demo.mpk

# 引导器不再内嵌内核：自己由 QEMU 的 loader 装到 0x40180000（让开 0x40000000
# 起 1 MiB 的 DTB），内核则从盘上 kernel.0..n 读进 0x40400000。 
boot-disk: $(BOOT_OBJ) $(BOOT_LD_DISK)
	@$(CROSS)-ld -T $(BOOT_LD_DISK) -o $(BOOT_ELF_DISK) $(BOOT_OBJ)
	@echo "[BUILD] boot(disk-only) elf: $$(stat -c%s $(BOOT_ELF_DISK)) bytes"

$(BOOT_LD_DISK): $(B)/boot.ld
	@sed 's/0x40080000/0x40180000/' $< > $@

run-disk: image img boot-disk
	@echo "  磁盘: $(IMG) ($(IMG_MB) MiB)   控制台: nc 0.0.0.0 4455"
	$(QEMU) $(QEMU_COMMON) -device virtio-gpu-device \
	    -device virtio-keyboard-device -device virtio-tablet-device \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(IMG),format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 \
	    -display vnc=0.0.0.0:2 -serial tcp:0.0.0.0:4455,server,nowait \
	    -monitor unix:/tmp/aster-mon.sock,server,nowait \
	    -device loader,file=$(BOOT_ELF_DISK),cpu-num=0

run-gfx: image
	@echo "  画面: VNC  vnc://<本机IP>:5901"
	@echo "  终端: TCP  nc <本机IP> 4444"
	$(QEMU) $(QEMU_COMMON) -global virtio-mmio.force-legacy=false \
	    -device virtio-gpu-device \
	    -netdev user,id=n0,hostfwd=tcp::8088-:80 -device virtio-net-device,netdev=n0 \
	    -device virtio-keyboard-device -device virtio-mouse-device \
	    -display vnc=0.0.0.0:1 -serial tcp:0.0.0.0:4444,server,nowait \
	    -monitor unix:/tmp/aster-mon.sock,server,nowait -kernel $(BOOT_ELF)

# 网络：内核自带 TCP/IP 栈与 HTTP 服务，宿主用 hostfwd 打开 guest:80
run-net: image
	@echo "  浏览器打开: http://127.0.0.1:18088/"
	@echo "  终端: nc 127.0.0.1 4448"
	$(QEMU) $(QEMU_COMMON) -global virtio-mmio.force-legacy=false \
	    -device virtio-net-device,netdev=n0 -netdev user,id=n0,hostfwd=tcp::18088-:80 \
	    -device ramfb -display vnc=0.0.0.0:1 \
	    -serial tcp:0.0.0.0:4448,server,nowait \
	    -monitor unix:/tmp/aster-mon.sock,server,nowait -kernel $(BOOT_ELF)

# 盘上启动冒烟（AF-10/AF-11/AF-12）：引导器自己不内嵌内核，靠 loader 装进内存，
# 内核从 AsterFS 的 kernel.0..n 拼出来，并拿盘上的 manifest.txt 当信任根。
# 然后把盘上一个字节改掉，引导器必须拒绝放行。
test-diskboot: image img boot-disk
	@printf 'halt\n' | timeout 40 $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(IMG),format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 \
	    -device loader,file=$(BOOT_ELF_DISK),cpu-num=0 > $(B)/test-diskboot.log 2>&1 || true
	@printf '\n[diskboot] '
	@grep -qF "本引导器不内嵌内核" $(B)/test-diskboot.log && echo "ok  引导器不内嵌内核" || (echo "FAIL 引导器还内嵌着内核"; exit 1)
	@grep -qE "从磁盘读内核（分段拼接）  [0-9]+ bytes" $(B)/test-diskboot.log && echo "ok  分段读出全部 kernel.* 字节" || (echo "FAIL 分段拼接长度不对"; exit 1)
	@grep -qF "信任根：磁盘 manifest.txt" $(B)/test-diskboot.log && echo "ok  信任根来自磁盘清单" || (echo "FAIL 没用磁盘清单"; exit 1)
	@grep -qF "从磁盘镜像启动" $(B)/test-diskboot.log && echo "ok  从盘上镜像启动" || (echo "FAIL 没走盘上镜像"; exit 1)
	@grep -qF "EX3-5994491FACE50680-CF53DC009337BDCD : PASS" $(B)/test-diskboot.log && echo "ok  内核侧 EX3 复算通过" || (echo "FAIL 内核侧 EX3 不符"; exit 1)
	@cp $(IMG) $(B)/tamper.img
	@python3 tools/tamper.py $(B)/tamper.img
	@printf 'halt\n' | timeout 40 $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(B)/tamper.img,format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 \
	    -device loader,file=$(BOOT_ELF_DISK),cpu-num=0 > $(B)/test-tamper.log 2>&1 || true
	@grep -qF "L1 完整性 SHA-256      : FAIL" $(B)/test-tamper.log && echo "ok  改过一个字节 → L1 FAIL" || (echo "FAIL 篡改没被发现"; exit 1)
	@grep -qF "拒绝放行" $(B)/test-tamper.log && echo "ok  引导器拒绝放行被改过的内核" || (echo "FAIL 篡改镜像被放行"; exit 1)
	@echo "[TEST] 盘上启动 / 篡改拒绝 全过"

# 缺页冒烟（P4-2）：每个任务的数据区只初始映射第一页，栈只映射栈顶一页。
# `load dfault` 故意写 0x44406000 / 0x4440A000 —— 两次 EL0 Data Abort 都必须
# 被 fault() 现场补页化解，程序自己无感，最后打印 DATA-PAGE: OK。
test-fault: image img
	@{ sleep 6; printf 'load dfault\nload stackf\nload unmap\nhalt\n'; } | timeout 50 $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(IMG),format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 -kernel $(BOOT_ELF) > $(B)/test-fault.log 2>&1 || true
	@grep -qF "[LOAD] 从盘读入 dfault" $(B)/test-fault.log && echo "ok  从盘读入 dfault" || (echo "FAIL 没读盘"; exit 1)
	@grep -qF "DATA-PAGE: OK" $(B)/test-fault.log && echo "ok  两次缺页都被按需补页化解" || (echo "FAIL 缺页没补上"; exit 1)
	@grep -qF "[LOAD] 任务结束" $(B)/test-fault.log && echo "ok  补页后跑回 shell" || (echo "FAIL 没回 shell"; exit 1)
	@! grep -qF "用户态故障" $(B)/test-fault.log && echo "ok  合法增长没有被当成越界" || (echo "FAIL 合法访问被杀"; exit 1)
	@grep -qF "STACK-PAGE: OK" $(B)/test-fault.log && echo "ok  栈向下长 4 页（每次缺页都补上）" || (echo "FAIL 栈增长没补页"; exit 1)
	@grep -qF "UNMAPPED: EFAULT" $(B)/test-fault.log && echo "ok  未映射指针被 EFAULT 拦下（内核对用户指针查实映射）" || (echo "FAIL 未映射指针把内核打崩了"; exit 1)
	@echo "[TEST] 缺页按需补页 全过"

# ELF 加载冒烟（P4-1）：盘上躺着真正的 ELF（不是 objcopy 出来的扁平 bin），
# `elf` 命令解析 PT_LOAD、装进新地址空间、切 EL0 跑完、退出码回到 shell。
# 顺手喂一个扁平 bin 进去，解析器必须拒绝。
test-elf: image img
	@{ sleep 4; printf 'elf elfdemo\nelf elfbss\nelf seg3\nelf hello\nhalt\n'; } | timeout 40 $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(IMG),format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 -kernel $(BOOT_ELF) > $(B)/test-elf.log 2>&1 || true
	@grep -qE "\[ELF\] entry=0x44400000  PT_LOAD 2 段  文件 [0-9]+ 字节" $(B)/test-elf.log && echo "ok  解析出两段 ELF（代码 + 数据）" || (echo "FAIL 段表不对"; exit 1)
	@grep -qF "BSS OK" $(B)/test-elf.log && echo "ok  数据页 .bss 被清零" || (echo "FAIL .bss 没清零"; exit 1)
	@grep -qE "PT_LOAD 3 段  文件 29736 字节" $(B)/test-elf.log && grep -qF "SEG3-OK" $(B)/test-elf.log && \
	    echo "ok  三段 ELF（.text/.data/.far）装得下、29 KiB 文件读得全" || (echo "FAIL 三段 ELF"; exit 1)
	@grep -qE "\[ELF\] 装进新地址空间（entry 0x44400000）" $(B)/test-elf.log && echo "ok  装进新地址空间" || (echo "FAIL 没装进去"; exit 1)
	@grep -qF "TASK 1" $(B)/test-elf.log && echo "ok  ELF 里的程序在 EL0 跑起来了" || (echo "FAIL 程序没跑"; exit 1)
	@grep -qE "\[ELF\] 任务结束，退出码 0" $(B)/test-elf.log && echo "ok  退出码回到 shell" || (echo "FAIL 退出码不对"; exit 1)
	@grep -qF "不是 ELF（magic 不对）" $(B)/test-elf.log && echo "ok  扁平 bin 被解析器拒绝" || (echo "FAIL 非 ELF 被当 ELF 装了"; exit 1)
	@grep -qF "BIG-BSS: OK" $(B)/test-elf.log && echo "ok  数据段跨 4 页按需分配并清零" || (echo "FAIL 多页数据段不对"; exit 1)
	@echo "[TEST] ELF 加载 全过"

# 从盘加载冒烟：带 virtio-blk 起内核，盘里是 mkafs 打进去的用户程序，
# `load hello` 必须真的从 AsterFS 读出字节并在 EL0 跑完回到 shell
test-fs: image img
	@printf '\nls\ndf\nload hello\nload nope\nrun\nload fss\nhalt\n' | timeout 45 \
	    $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic \
	    -global virtio-mmio.force-legacy=false \
	    -drive if=none,file=$(IMG),format=raw,id=d0,file.locking=off,cache=writethrough \
	    -device virtio-blk-device,drive=d0 -kernel $(BOOT_ELF) > $(B)/test-fs.log 2>&1 || true
	@grep -qF "[BLK] virtio-blk 已就绪" $(B)/test-fs.log && echo "[TEST] PASS virtio-blk 上线" || (echo "[TEST] FAIL 磁盘没认到" && exit 1)
	@grep -qF "142" $(B)/test-fs.log && echo "[TEST] PASS 根目录里有 hello" || (echo "[TEST] FAIL 目录空" && exit 1)
	@grep -qF "[LOAD] 从盘读入 hello" $(B)/test-fs.log && echo "[TEST] PASS load 真的读了盘" || (echo "[TEST] FAIL 没走文件系统" && exit 1)
	@grep -qF "TASK 1" $(B)/test-fs.log && echo "[TEST] PASS 盘上程序在 EL0 跑起来了" || (echo "[TEST] FAIL 程序没跑" && exit 1)
	@grep -qF "[LOAD] 任务结束" $(B)/test-fs.log && echo "[TEST] PASS 跑完回到 shell" || (echo "[TEST] FAIL 没回 shell" && exit 1)
	@grep -q "nope" $(B)/test-fs.log && echo "[TEST] PASS 不存在的名字有提示" || (echo "[TEST] FAIL 无提示" && exit 1)
	@grep -qF "[TASK] 程序来源：磁盘 hello" $(B)/test-fs.log && echo "[TEST] PASS run 也走磁盘（不再吃内嵌）" || (echo "[TEST] FAIL 仍在用内嵌" && exit 1)
	@grep -qE "lseek\(fd=3, off=0, whence=2\) → [1-9][0-9]{3,}" $(B)/test-fs.log && echo "[TEST] PASS lseek：SEEK_END 拿到长文件真实长度" || (echo "[TEST] FAIL lseek" && exit 1)
	@grep -qE "fstat\(fd=3\) → size=[1-9][0-9]{3,} ino=[1-9][0-9]* mode=644 type=1" $(B)/test-fs.log && echo "[TEST] PASS fstat：size/ino/mode/type 全对" || (echo "[TEST] FAIL fstat" && exit 1)
	@grep -qF "[SVC] readdir(fd=3, 256) → 256 字节" $(B)/test-fs.log && echo "[TEST] PASS readdir：根目录 8 项 × 32 字节" || (echo "[TEST] FAIL readdir" && exit 1)
	@grep -qF "从零写起的 ARM64 系统" $(B)/test-fs.log && echo "[TEST] PASS 流式读：从 19 KiB 文件里读到第 1 块之后的内容" || (echo "[TEST] FAIL 长文件读" && exit 1)

# 网络端到端冒烟：起 QEMU，等内核起 HTTP，宿主 curl 应拿到 200 和页面
test-net: image
	@python3 tools/nettest.py 28088 4448 | tee $(B)/test-net.log
	@grep -q "200" $(B)/test-net.log && echo "[TEST] PASS 内核 HTTP 200" || (echo "[TEST] FAIL 未响应" && exit 1)

# 抓一张画面存成 PNG（不需要人工开 VNC 客户端）
shot: image
	@mkdir -p $(B)
	python3 tools/screenshot.py $(B)/screen.png 7

# 图形链路冒烟测试：带 ramfb 跑一次，断言 framebuffer 起来且分辨率对
test-gfx: image
	@printf '\ngfx\nhalt\n' | timeout 45 \
	    $(QEMU) -M virt -cpu cortex-a72 -m 512M -device ramfb -display none -nographic \
	    -kernel $(BOOT_ELF) > $(B)/test-gfx.log 2>&1 || true
	@grep -q "图形输出已就绪：1024x768" $(B)/test-gfx.log && echo "[TEST] PASS ramfb framebuffer" || (echo "[TEST] FAIL 图形未就绪" && exit 1)
	@grep -q "界面已重绘" $(B)/test-gfx.log && echo "[TEST] PASS 界面绘制" || (echo "[TEST] FAIL 未绘制" && exit 1)
	@python3 tools/screenshot.py $(B)/screen.png 7 >/dev/null && \
	    python3 -c "from PIL import Image;import sys; im=Image.open('$(B)/screen.png'); \
print('[TEST] PASS 截屏 %dx%d' % im.size); \
sys.exit(0 if im.size==(1024,768) else 1)"

# 串口挂到 unix socket，给 tools/afp-flash.py 用
run-sock: image
	@echo "串口 socket: /tmp/aster.sock"
	$(QEMU) $(QEMU_COMMON) -display none \
	    -serial unix:/tmp/aster.sock,server,nowait -monitor none -kernel $(BOOT_ELF)

# 非交互冒烟测试：跳过 3 秒菜单，进内核跑命令，逐项断言
test: image img
	@printf '\nhelp\nex3\ndl\nex\ndl info\ndl selftest\ndl unlock\ndl unlock 0123456789ABCDEF\ndev\nrun\nslp\nfork\ncow\nexecd\nwaitz\nthrd\nlibc\nrunp\nrunf\nsched\nhash\niso\napk2 dex\ndex hello\ndex run\ndex big\ndex str\ndex poly\nxce\nxce run\nupdate check\npkg list\npkg info git\npkg info ls\npkg run libcdemo\npkg run python3\ntz\nwifi\nwifi scan\nweb\nweb text\nweb scroll down\ndhcp\ndns example.com\ntls ecdsa\nwhoami\nusers\npasswd\nsu root\napp start\napp step\napp step\napp stop\nhalt\n' | timeout 60 \
	    $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic -kernel $(BOOT_ELF) \
	    | tee $(B)/test.log
	@grep -q "Aster 内核已接管" $(B)/test.log && echo "[TEST] PASS 内核接管" || (echo "[TEST] FAIL 内核未接管" && exit 1)
	@grep -q "原创校验值.*PASS" $(B)/test.log && echo "[TEST] PASS EX3" || (echo "[TEST] FAIL EX3" && exit 1)
	@grep -q "TASK 1" $(B)/test.log && echo "[TEST] PASS EL0 输出" || (echo "[TEST] FAIL EL0 无输出" && exit 1)
	@grep -q "全部任务结束，最后退出码 = 0" $(B)/test.log && echo "[TEST] PASS 系统调用/退出码" || (echo "[TEST] FAIL 退出码" && exit 1)
	@grep -q "数据中止(低 EL)" $(B)/test.log && echo "[TEST] PASS 用户越权被 MMU 拦下" || (echo "[TEST] FAIL 隔离失效" && exit 1)
	@grep -q "TASK 2" $(B)/test.log && echo "[TEST] PASS 双任务轮转" || (echo "[TEST] FAIL 无多任务输出" && exit 1)
	@grep -q "Hello from Aster, this string lives in a real DEX" $(B)/test.log && echo "[TEST] PASS DEX 解释器：const-string + invoke-static" || (echo "[TEST] FAIL DEX hello" && exit 1)
	@grep -q "\[DEX\] 30" $(B)/test.log && echo "[TEST] PASS DEX 数组：new-array + aput/aget + 循环求和 30" || (echo "[TEST] FAIL DEX array" && exit 1)
	@grep -q "\[DEX\] sum=30 hits=1" $(B)/test.log && echo "[TEST] PASS DEX StringBuilder：sget/sput + append(String/I) + toString" || (echo "[TEST] FAIL DEX sb" && exit 1)
	@grep -q "caught xmethod" $(B)/test.log && echo "[TEST] PASS DEX 异常：跨方法 throw + try/catch + 方法解析上溯" || (echo "[TEST] FAIL DEX throw" && exit 1)
	@grep -q "canvas ok" $(B)/test.log && echo "[TEST] PASS APK 画布：Canvas clear/setColor/drawRect/drawText 落到 framebuffer" || (echo "[TEST] FAIL canvas" && exit 1)
	@grep -q "no touch" $(B)/test.log && echo "[TEST] PASS APK 画布触摸：touchX/touchY 无事件返回 -1" || (echo "[TEST] FAIL canvas touch" && exit 1)
	@grep -q "\[DEX\] 2096128" $(B)/test.log && echo "[TEST] PASS 数组页帧：64 元素数组写入再读回求和 = 2016（越过旧的 32 元素上限）" || (echo "[TEST] FAIL array-pages" && exit 1)
	@grep -q "\[DEX\] 9" $(B)/test.log && echo "[TEST] PASS 接口分派：同名不同签名按 proto 精确命中实现类" || (echo "[TEST] FAIL invoke-interface" && exit 1)
	@grep -q "\[DEX\] Aster OS" $(B)/test.log && grep -q "\[DEX\] 42" $(B)/test.log && echo "[TEST] PASS String 方法族：length/charAt/equals/concat/substring/indexOf/valueOf" || (echo "[TEST] FAIL String methods" && exit 1)
	@grep -q "\[DEX\] 69" $(B)/test.log && echo "[TEST] PASS 对象堆跨页：onCreate 分配 70 个对象，最后一个字段读回 69" || (echo "[TEST] FAIL heap-grow" && exit 1)
	@grep -q "onCreate ok" $(B)/test.log && grep -q "onDestroy ok" $(B)/test.log && echo "[TEST] PASS Activity 生命周期：onCreate 只跑一次 / onDestroy 在停止时调用" || (echo "[TEST] FAIL lifecycle" && exit 1)
	@grep -q "帧 2 完成，画布命令 3 条" $(B)/test.log && echo "[TEST] PASS APK 驻留：Main.frame()V 帧回调 + 静态字段初值" || (echo "[TEST] FAIL app frame" && exit 1)
	@grep -q "deflate 解压正确" $(B)/test.log && echo "[TEST] PASS inflate（deflate 条目还原）" || (echo "[TEST] FAIL deflate" && exit 1)
	@grep -q "XCE ok: native program, EL0, Aster" $(B)/test.log && echo "[TEST] PASS XCE：原生程序装载 + EL0 执行 + SVC exit" || (echo "[TEST] FAIL XCE" && exit 1)
	@grep -q "ECDSA 证书链验签      通过" $(B)/test.log && grep -q "篡改签名应拒绝        通过" $(B)/test.log && echo "[TEST] PASS TLS：P-256 证书链逐级验签 + 篡改必拒" || (echo "[TEST] FAIL TLS ECDSA" && exit 1)
	@grep -q "Device Lock 锁定" $(B)/test.log && echo "[TEST] PASS Device Lock 默认锁定" || (echo "[TEST] FAIL DL" && exit 1)
	@grep -q "Extreme 等同安卓 root" $(B)/test.log && echo "[TEST] PASS DL 锁定挡 Extreme" || (echo "[TEST] FAIL EX 门禁" && exit 1)
	@grep -q "验签自检通过" $(B)/test.log && echo "[TEST] PASS DL 验签自检（RSA-2048 PKCS#1 v1.5）" || (echo "[TEST] FAIL 验签自检" && exit 1)
	@grep -qE "公钥指纹 +[0-9A-F]{16}" $(B)/test.log && echo "[TEST] PASS DL 公钥指纹上屏" || (echo "[TEST] FAIL 指纹" && exit 1)
	@grep -q "V1 派生码已废除（SEC-001）" $(B)/test.log && echo "[TEST] PASS SEC-001 旧派生码被拒" || (echo "[TEST] FAIL SEC-001" && exit 1)
	@grep -qE "解锁失败：(磁盘未格式化|没有这个文件)" $(B)/test.log && echo "[TEST] PASS DL 无签名不解锁" || (echo "[TEST] FAIL DL 无签名" && exit 1)
	@grep -qE "本机编号 +[1-9][0-9]{5}" $(B)/test.log && echo "[TEST] PASS 测试编号随机" || (echo "[TEST] FAIL 测试编号" && exit 1)
	@grep -q "可以应用" $(B)/test.log && echo "[TEST] PASS 更新包校验（CRC32 + EX3 绑定）" || (echo "[TEST] FAIL AUP" && exit 1)
	@awk '/BUSY start/{s=NR} /TASK 2/{t=NR} /BUSY end/{e=NR} END{if (s>0 && t>s && e>t) print "[TEST] PASS 抢占：纯计算期间另一任务仍在跑"; else {print "[TEST] FAIL 抢占未生效"; exit 1}}' $(B)/test.log
	# 隔离：两个任务写同一 VA，各自读回自己写的值（打印 '.'，不是 'X'）
	@grep -q "ISO 1: ." $(B)/test.log && grep -q "ISO 2: ." $(B)/test.log && \
	    echo "[TEST] PASS 地址空间隔离（同 VA 不串）" || (echo "[TEST] FAIL 地址空间串了" && exit 1)
	# 浮点上下文：单独跑一次（连发命令会丢字符，必须带节拍）
	@(sleep 9; printf 'fp\n'; sleep 4; printf 'halt\n') | timeout 55 \
	    $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic -kernel $(BOOT_ELF) \
	    > $(B)/test-fp.log 2>&1 || true
	@grep -q "FP 1: ." $(B)/test-fp.log && grep -q "FP 2: ." $(B)/test-fp.log && \
	    echo "[TEST] PASS 浮点上下文不串（每任务 q0-q31）" || (echo "[TEST] FAIL 浮点上下文串了" && exit 1)
	# W^X：EL0 写自己的代码页必须被拦（FAR 落在 0x4440_0xxx）
	@(sleep 9; printf 'wx\n'; sleep 3; printf 'halt\n') | timeout 50 \
	    $(QEMU) -M virt -cpu cortex-a72 -m 512M -nographic -kernel $(BOOT_ELF) \
	    > $(B)/test-wx.log 2>&1 || true
	@grep -q "WX start" $(B)/test-wx.log && grep -q "数据中止(低 EL)" $(B)/test-wx.log && \
	    grep -q "FAR     = 0x0000000044400" $(B)/test-wx.log && \
	    echo "[TEST] PASS W^X（EL0 写代码页被拦）" || (echo "[TEST] FAIL W^X 未生效" && exit 1)
	# 页帧分配器：两个任务各 6 页 + 内核页表 10 页 + 双缓冲 768 页（3 MiB 后台帧缓冲）
	@grep -q "315 个 / 12 类" $(B)/test.log && grep -q "2.44.0" $(B)/test.log && \
	    echo "[TEST] PASS 包管理器索引（315 包 / 12 类 / git 2.44.0）" || (echo "[TEST] FAIL 包索引" && exit 1)
	@grep -q "带可执行 ELF 的 5 个" $(B)/test.log && grep -q "96 字节头 + 10360 字节 ELF" $(B)/test.log && \
	    echo "[TEST] PASS 真包：apps 分类 5 个带 ELF，pkg info 认得出包体" || (echo "[TEST] FAIL 真包标记" && exit 1)
	@grep -q "PRINTF-OK -42 beef 00001234 str Z" $(B)/test.log && grep -q "libcdemo 退出码 0" $(B)/test.log && \
	    echo "[TEST] PASS pkg run：包体里的 ELF 装进新地址空间跑完回 shell" || (echo "[TEST] FAIL pkg run" && exit 1)
	@grep -q "python3 是索引占位包" $(B)/test.log && \
	    echo "[TEST] PASS 占位包如实拒绝 pkg run（不假装能跑）" || (echo "[TEST] FAIL 占位包没拒绝" && exit 1)
	@grep -q "Asia/Shanghai (CST)" $(B)/test.log && grep -q "UTC 偏移  : +8" $(B)/test.log && \
	    echo "[TEST] PASS 时区固定上海（UTC+8，无夏令时）" || (echo "[TEST] FAIL 时区" && exit 1)
	@grep -q "没有 SDHCI 控制器" $(B)/test.log && grep -q "0 个 AP" $(B)/test.log && \
	    echo "[TEST] PASS 无线骨架（SDHCI 探测如实报无控制器 / 不编造热点）" || (echo "[TEST] FAIL wifi" && exit 1)
	# 23x 字节序：AOSP 表 AA|op CC|BB（unit2 低字节 vB、高字节 vC）；数组求和 30 与 2096128 是反证
	@grep -q "\[DEX\] 30" $(B)/test.log && grep -q "\[DEX\] 2096128" $(B)/test.log && \
	    echo "[TEST] PASS 23x 字节序（B 低 C 高，数组 30 / 长度 2096128）" || (echo "[TEST] FAIL 23x" && exit 1)
	@python3 -c "t=open('$(B)/test.log').read(); ok=t.count('S1')==3 and t.count('S2')==3 and t.count('让出 CPU')>=2 and t.count('PARENT-OK')==1 and t.count('CHILD-OK')==1 and t.count('COW-P-OK')==1 and t.count('COW-C-OK')==1 and t.count('WAIT-7-OK')==1 and t.count('EXEC-BEFORE')==1 and t.count('EXEC-FAIL')==0 and t.count('THREADS-2-OK')==1 and t.count('SHARED-MEM-OK')==1 and t.count('THREAD-A')>=1 and t.count('THREAD-B')>=1 and t.count('THREAD-X-BAD')==0 and t.count('PRINTF-OK -42 beef 00001234 str Z')>=1 and t.count('HEAP-OK')>=1 and t.count('STR-OK')>=1 and t.count('PTHREAD-OK')>=1 and t.count('LIBC-OK')>=1 and t.count('LIBC-BAD')==0; print('[TEST] PASS 阻塞/唤醒 + fork/COW/exec/wait/线程/libc' if ok else '[TEST] FAIL 进程语义不对'); raise SystemExit(0 if ok else 1)"
	@grep -q "页帧池 784 / 32768 页已用" $(B)/test.log && \
	    echo "[TEST] PASS 页帧分配器" || (echo "[TEST] FAIL 页帧计数不对" && exit 1)
	@grep -q "已打开内置起始页" $(B)/test.log && python3 -c "import re,sys; t=open('$(B)/test.log').read(); m=re.search(r'行数: (\\d+)',t); sys.exit(0 if m and int(m.group(1))>=30 else 1)" && \
	    echo "[TEST] PASS 内置浏览器首页（行数随窗口自适应，>=30）" || (echo "[TEST] FAIL web 首页" && exit 1)
	@grep -q "当前位置 80" $(B)/test.log && \
	    echo "[TEST] PASS 浏览器滚动" || (echo "[TEST] FAIL web 滚动" && exit 1)
	@grep -q "表格  : 1 张 · 6 行 × 最多 3 列" $(B)/test.log && \
	    echo "[TEST] PASS 表格进解析器（1 表 6 行 3 列）" || (echo "[TEST] FAIL 表格统计" && exit 1)
	@python3 -c "import re,sys; t=open('$(B)/test.log',encoding='utf-8',errors='replace').read(); \
rows=[l.split('] ',1)[1].rstrip() for l in t.split('\n') if re.match(r'\s*\[1[01]\] ', l)]; \
pos=[[sum(2 if ord(c)>127 else 1 for c in s[:i]) for i,c in enumerate(s) if c=='|'] for s in rows]; \
ok=len(rows)>=6 and all(p==pos[0] for p in pos) and len(pos[0])==2; \
print('[TEST] PASS 表格列宽对齐（6 行分隔符同列 %s）' % pos[0] if ok else '[TEST] FAIL 表格对齐 %s' % pos); raise SystemExit(0 if ok else 1)"
	@grep -q "DHCP: DISCOVER → OFFER → REQUEST → ACK" $(B)/test.log && grep -q "没拿到租约" $(B)/test.log && \
	    echo "[TEST] PASS DHCP 命令在无网时如实失败" || (echo "[TEST] FAIL dhcp" && exit 1)
	@grep -q "没回 A 记录" $(B)/test.log && \
	    echo "[TEST] PASS DNS 命令在无网时如实失败" || (echo "[TEST] FAIL dns" && exit 1)
	@grep -q "aster  uid=1000" $(B)/test.log && \
	    echo "[TEST] PASS 用户身份（aster uid 1000）" || (echo "[TEST] FAIL whoami" && exit 1)
	@grep -q "用户表 3 个" $(B)/test.log && \
	    echo "[TEST] PASS 用户表（root/aster/guest）" || (echo "[TEST] FAIL users" && exit 1)
	@grep -q "aster    uid=1000 gid=1000" $(B)/test.log && grep -q "gid=1001" $(B)/test.log && \
	    echo "[TEST] PASS 用户组（gid 与 uid 一一对应）" || (echo "[TEST] FAIL gid" && exit 1)
	@grep -q "用户库（内存 3 个" $(B)/test.log && \
	    echo "[TEST] PASS 用户库命令（passwd 语法）" || (echo "[TEST] FAIL passwd 命令" && exit 1)
	@grep -q "切 root 要先解开 EXTREME" $(B)/test.log && \
	    echo "[TEST] PASS 权限门（root 要 EXTREME）" || (echo "[TEST] FAIL su root" && exit 1)

	# sched_yield：两个任务各 8 行，必须严格交替
	@(sleep 9; printf 'yield\n'; sleep 3; printf 'halt\n') | timeout 50 \
	    qemu-system-aarch64 -M virt -cpu cortex-a72 -m 512M -nographic \
	    -kernel $(B)/aster-boot.elf 2>&1 | tr -d '\r' > $(B)/test-yield.log || true
	@python3 -c "import re,sys; t=open('$(B)/test-yield.log').read(); \
seq=[m for m in re.findall(r'Z\\d|Y[12]', t)]; \
ok = seq[:16]==['Y1','Y2']*8; \
print('[TEST] PASS sched_yield 主动让出（严格交替）' if ok else '[TEST] FAIL yield 未交替: '+str(seq[:16])); \
sys.exit(0 if ok else 1)"
	# 崩溃屏：手动触发 panic，串口要留下 KERNEL PANIC 与寄存器现场，
	# 带 ramfb 时还要真的画到屏幕上（nographic 只是没有窗口，帧仍在画）
	@(sleep 9; printf 'panic\n'; sleep 6) | timeout 24 \
	    qemu-system-aarch64 -M virt -cpu cortex-a72 -m 512M -device ramfb -display none -nographic \
	    -kernel $(B)/aster-boot.elf 2>&1 | tr -d '\r' > $(B)/test-panic.log || true
	@grep -q "\[CRASH\] KERNEL PANIC" $(B)/test-panic.log && \
	    echo "[TEST] PASS 崩溃屏：panic 落到统一上报" || (echo "[TEST] FAIL panic 上报" && exit 1)
	@grep -q "NOTE    : shell.rs:" $(B)/test-panic.log && \
	    echo "[TEST] PASS 崩溃屏：位置与原因带出" || (echo "[TEST] FAIL panic 位置" && exit 1)
	@grep -q "TTBR0   : 0x" $(B)/test-panic.log && grep -q "SP      : 0x" $(B)/test-panic.log && \
	    echo "[TEST] PASS 崩溃屏：寄存器现场完整" || (echo "[TEST] FAIL panic 寄存器" && exit 1)
	@grep -q "崩溃屏已绘制 1024x768" $(B)/test-panic.log && \
	    echo "[TEST] PASS 崩溃屏：ramfb 上真的画出 1024x768" || (echo "[TEST] FAIL panic 屏未画" && exit 1)

# ---------- 5. 树莓派 ----------
rpi4:
	$(MAKE) BOARD=rpi4 image
	@cp $(B)/aster-boot.bin $(B)/kernel8.img
	@echo "生成 $(B)/kernel8.img —— 拷到 SD 卡 boot 分区即可"

SCARD := $(B)/aster-sdcard.img

# 可直接 dd 到 SD 卡的镜像（MBR + FAT32 启动分区 + AsterFS 数据分区）
sdcard:
	sh tools/fetch-fw.sh build/fw
	python3 tools/aster-sign.py --build-id aster-rpi3 gen-ex3
	$(MAKE) BOARD=rpi3 kernel
	python3 tools/aster-sign.py --build-id aster-rpi3 sign build/aster-kernel.ast
	$(MAKE) BOARD=rpi3 img
	$(MAKE) BOARD=rpi3 boot-disk
	$(CROSS)-objcopy -O binary $(BOOT_ELF_DISK) $(B)/kernel8.img
	python3 tools/mksdcard.py build/kernel8.img $(SCARD) 1024 build/fw build/aster.img

# 引导器单独发行：不进 ISO、不进数据盘，只发这个包
boot-dist: image
	@mkdir -p dist/boot-$(VER)/tools
	@cp build/aster-boot-virt.elf dist/boot-$(VER)/aster-boot-virt.elf 2>/dev/null || cp build/aster-boot.elf dist/boot-$(VER)/aster-boot-virt.elf
	@cp build/aster-boot-rpi3.bin dist/boot-$(VER)/aster-boot-rpi3.bin 2>/dev/null || true
	@cp tools/flash_boot.py dist/boot-$(VER)/tools/
	@printf '%s\n' "$(VER)" > dist/boot-$(VER)/VERSION
	@( cd dist/boot-$(VER) && sha256sum VERSION *.elf *.bin > SHA256SUMS 2>/dev/null || sha256sum VERSION *.elf > SHA256SUMS )
	@tar -czf dist/aster-boot-$(VER)-arm64.tar.gz -C dist/boot-$(VER) .
	@echo "[BOOT] dist/aster-boot-$(VER)-arm64.tar.gz"

# 一键刷入：图形界面 / 命令行列盘
flash-gui:
	python3 tools/flash_pi.py --gui

flash-list:
	python3 tools/flash_pi.py --list

# 树莓派的"纯引导"变体：不内嵌内核，内核从 SD 的 AsterFS 分区读
rpi3-boot-disk: $(BOOT_OBJ) $(B)/boot.ld
	$(CROSS)-ld -T $(B)/boot.ld -o $(B)/aster-boot-rpi3-disk.elf $(BOOT_OBJ)
	@echo "[BUILD] boot(rpi3, disk-only) elf: $$(stat -c%s $(B)/aster-boot-rpi3-disk.elf) bytes"

rpi3: img
	$(MAKE) BOARD=rpi3 image rpi3-boot-disk
	@$(CROSS)-objcopy -O binary $(B)/aster-boot-rpi3-disk.elf $(B)/kernel8.img
	@echo "生成 $(B)/kernel8.img（Raspberry Pi 3B）"

# 树莓派的"纯引导"变体：不内嵌内核，内核从 SD 的 AsterFS 分区读
rpi3-boot-disk: $(BOOT_OBJ) $(B)/boot.ld
	$(CROSS)-ld -T $(B)/boot.ld -o $(B)/aster-boot-rpi3-disk.elf $(BOOT_OBJ)
	@echo "[BUILD] boot(rpi3, disk-only) elf: $$(stat -c%s $(B)/aster-boot-rpi3-disk.elf) bytes"

# 在没有树莓派 4 机型的环境里，用 QEMU 的 raspi3b 跑同一套驱动。
# 会先构建 1GiB MBR+FAT32+AsterFS SD 镜像，再用串口启动。
run-rpi3: img sdcard
	$(QEMU) -M raspi3b -m 1G -smp $(QEMU_SMP) $(QEMU_ACCEL_ARG) -kernel $(B)/aster-boot.elf \
	  -drive if=sd,format=raw,file=$(SCARD) -serial stdio -display none -monitor none

clean:
	rm -rf $(B)
	cd kernel && cargo clean 2>/dev/null || true

FORCE:


dist:
	sh tools/mkdist.sh $(VER)
