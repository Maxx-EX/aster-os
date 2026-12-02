/* AsterLibc — 系统调用层（Aster 自己的编号，非 Linux ABI）
 * syscall 约定与内核 exceptions.rs 一致：x8=号，x0..x3=参数，返回值在 x0。
 */
#ifndef ASTER_SYS_H
#define ASTER_SYS_H

#define SYS_WRITE 64
#define SYS_EXIT 93
#define SYS_SLEEP 1000
#define SYS_FORK 220
#define SYS_EXECVE 221
#define SYS_CLONE 222
#define SYS_WAIT 260

/* 用户 VA 布局常量（与内核 mmu::user_va 保持一致） */
#define USER_CODE 0x44400000UL
#define USER_DATA 0x44402000UL
#define USER_DATA_MAX 0x44422000UL
#define USER_STACK_TOP 0x444F0000UL

static inline long ast_sys4(long n, long a, long b, long c, long d) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a;
    register long x1 __asm__("x1") = b;
    register long x2 __asm__("x2") = c;
    register long x3 __asm__("x3") = d;
    __asm__ volatile("svc #0"
                     : "+r"(x0)
                     : "r"(x8), "r"(x1), "r"(x2), "r"(x3)
                     : "memory");
    return x0;
}

static inline long ast_sys3(long n, long a, long b, long c) { return ast_sys4(n, a, b, c, 0); }
static inline long ast_sys2(long n, long a, long b) { return ast_sys4(n, a, b, 0, 0); }
static inline long ast_sys1(long n, long a) { return ast_sys4(n, a, 0, 0, 0); }
static inline long ast_sys0(long n) { return ast_sys4(n, 0, 0, 0, 0); }

#define SYS_OPEN 56
#define SYS_CLOSE 57
#define SYS_READDIR 61
#define SYS_READ 63

static inline long ast_open(const char *path, int wr) { return ast_sys4(SYS_OPEN, 0, (long)path, wr, 0); }
static inline long ast_close(int fd) { return ast_sys1(SYS_CLOSE, fd); }
static inline long ast_read(int fd, void *buf, unsigned long len) {
    return ast_sys3(SYS_READ, fd, (long)buf, (long)len);
}
static inline long ast_readdir(int fd, void *buf, unsigned long len) {
    return ast_sys3(SYS_READDIR, fd, (long)buf, (long)len);
}

static inline long ast_write(int fd, const void *buf, unsigned long len) {
    return ast_sys3(SYS_WRITE, fd, (long)buf, (long)len);
}
__attribute__((noreturn)) static inline void ast_exit(int code) {
    ast_sys1(SYS_EXIT, code);
    __builtin_unreachable();
}
static inline long ast_sleep(long ms) { return ast_sys1(SYS_SLEEP, ms); }
static inline long ast_fork(void) { return ast_sys0(SYS_FORK); }
static inline long ast_execve(const char *path) { return ast_sys1(SYS_EXECVE, (long)path); }
static inline long ast_execve_args(const char *path, const char *args) { return ast_sys2(SYS_EXECVE, (long)path, (long)args); }
static inline long ast_exec_arg(char *buf, long cap) { return ast_sys2(1090, (long)buf, cap); }
static inline long ast_wait(long pid) { return ast_sys1(SYS_WAIT, pid); }
static inline long ast_clone(long entry, long arg, long sp, long tls) {
    return ast_sys4(SYS_CLONE, entry, arg, sp, tls);
}

#endif
