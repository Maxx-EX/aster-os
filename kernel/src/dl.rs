// Aster Kernel — DL 锁（Device Lock）与开发者测试模式
//
// 三层概念，各管一层，不要混：
//   1. DL 锁      设备锁，默认锁死。底层命令（peek/poke/fmt/刷写）全部拒绝。
//                 解锁码不是屏幕上的公开值，要拿 "ASTER 刷机软件" 用本机 EX3
//                 算出来：code = HMAC(SHA256("ASTER-DL-UNLOCK-V1" ‖ EX3), "UNLOCK")[:8]
//   2. Extreme    等同安卓 root。开启前提是 DL 已解，否则不给开。
//   3. 测试模式   开发者内定编号激活。编号每次随机（6 位），激活码是三层
//                 HMAC 链，三把钥匙各由不同标签派生，第三把还绑了编号：
//                 k1 = SHA256("ASTER-DL-TEST-K1" ‖ EX3)
//                 k2 = SHA256("ASTER-DL-TEST-K2" ‖ EX3)
//                 k3 = SHA256("ASTER-DL-TEST-K3" ‖ EX3 ‖ id)
//                 code = hex8(HMAC(k3, HMAC(k2, HMAC(k1, id))))
//                 设备只收加密后的值，编号本身不上屏给别人看也算不上秘密。
#![allow(static_mut_refs)]

use core::arch::asm;

extern "C" {
    fn aster_c_sha256(data: *const u8, len: u64, out: *mut u8);
    fn aster_c_hmac(key: *const u8, klen: u64, data: *const u8, dlen: u64, out: *mut u8);
}

const K_UNLOCK: &[u8] = b"ASTER-DL-UNLOCK-V1";
const K1: &[u8] = b"ASTER-DL-TEST-K1";
const K2: &[u8] = b"ASTER-DL-TEST-K2";
const K3: &[u8] = b"ASTER-DL-TEST-K3";

pub fn sha256(d: &[u8]) -> [u8; 32] {
    let mut o = [0u8; 32];
    unsafe { aster_c_sha256(d.as_ptr(), d.len() as u64, o.as_mut_ptr()) };
    o
}

pub fn hmac(key: &[u8], d: &[u8]) -> [u8; 32] {
    let mut o = [0u8; 32];
    unsafe { aster_c_hmac(key.as_ptr(), key.len() as u64, d.as_ptr(), d.len() as u64, o.as_mut_ptr()) };
    o
}

/// EX3 用它公开的那 16 字节（EX3_TAG 的 32 个 hex），
/// 这样刷机软件只要读到 build/manifest.txt 的 ex3 行就能算出同一串码。
fn ex3_pub() -> &'static [u8] {
    &crate::ex3::EX3[..16]
}

/// 标签 ‖ EX3[16] → 一把 32 字节钥匙
fn key_for(label: &[u8]) -> [u8; 32] {
    let mut buf = [0u8; 64];
    let n = label.len();
    buf[..n].copy_from_slice(label);
    buf[n..n + 16].copy_from_slice(ex3_pub());
    sha256(&buf[..n + 16])
}

/// 第三把钥匙：标签 ‖ EX3 ‖ 编号，三层里唯一和本次编号绑定的
fn key3_for(id: u32) -> [u8; 32] {
    let mut buf = [0u8; 64];
    let n = K3.len();
    buf[..n].copy_from_slice(K3);
    buf[n..n + 16].copy_from_slice(ex3_pub());
    buf[n + 16..n + 20].copy_from_slice(&id.to_le_bytes());
    sha256(&buf[..n + 20])
}

/// 8 字节 → 16 个大写 hex（写进自己的缓冲，避免冲突）
fn hex16(b: &[u8], out: &mut [u8; 16]) {
    for i in 0..8 {
        let hi = (b[i] >> 4) & 0xf;
        let lo = b[i] & 0xf;
        out[i * 2] = if hi < 10 { b'0' + hi } else { b'A' + hi - 10 };
        out[i * 2 + 1] = if lo < 10 { b'0' + lo } else { b'A' + lo - 10 };
    }
}

/// 规范化输入：只留十六进制字符、转大写，正好 16 个才算合法
fn norm(code: &str, out: &mut [u8; 16]) -> bool {
    let mut n = 0usize;
    for c in code.chars() {
        if c == '-' || c == ' ' {
            continue;
        }
        if !c.is_ascii_hexdigit() {
            return false;
        }
        if n >= 16 {
            return false;
        }
        out[n] = (c as u8).to_ascii_uppercase();
        n += 1;
    }
    n == 16
}

static mut LOCKED: bool = true;
static mut TEST_ON: bool = false;
static mut DEV_ID: u32 = 0;
static mut ID_SEQ: u64 = 0;

pub fn locked() -> bool {
    unsafe { LOCKED }
}

pub fn set_locked(v: bool) {
    unsafe { LOCKED = v }
}

pub fn test_mode() -> bool {
    unsafe { TEST_ON }
}

pub fn set_test(v: bool) {
    unsafe { TEST_ON = v }
}

// ---------------------------- DL 解锁 ----------------------------

/// 本机解锁码（刷机软件算出来的那个）
pub fn unlock_code() -> &'static str {
    static mut BUF: [u8; 16] = [0; 16];
    let k = key_for(K_UNLOCK);
    let mac = hmac(&k, b"UNLOCK");
    unsafe {
        hex16(&mac, &mut BUF);
        core::str::from_utf8_unchecked(&BUF)
    }
}

pub fn check_unlock(code: &str) -> bool {
    let mut got = [0u8; 16];
    if !norm(code, &mut got) {
        return false;
    }
    let mut want = [0u8; 16];
    let k = key_for(K_UNLOCK);
    let mac = hmac(&k, b"UNLOCK");
    hex16(&mac, &mut want);
    // 逐字节比较，不提前 return
    let mut eq = 0u8;
    for i in 0..16 {
        eq |= got[i] ^ want[i];
    }
    eq == 0
}

// ---------------------------- 测试激活 ----------------------------

fn gen_id() -> u32 {
    let cnt: u64;
    unsafe { asm!("mrs {}, cntpct_el0", out(reg) cnt) };
    let seq = unsafe {
        ID_SEQ = ID_SEQ.wrapping_add(1);
        ID_SEQ
    };
    let x = cnt.rotate_left(19) ^ (seq.wrapping_mul(0x9e37_79b9)) ^ ((crate::ex3::EX3[2] as u64) << 24);
    ((x % 900_000) + 100_000) as u32
}

/// 当前待激活编号（首次取号时随机生成）
pub fn dev_id() -> u32 {
    unsafe {
        if DEV_ID == 0 {
            DEV_ID = gen_id();
        }
        DEV_ID
    }
}

/// 换一个新编号（激活前可反复换）
pub fn new_dev_id() -> u32 {
    unsafe { DEV_ID = gen_id() };
    dev_id()
}

/// 6 位编号上屏（不足补 0）
pub fn id_str() -> &'static str {
    static mut B: [u8; 6] = [0; 6];
    let id = dev_id();
    unsafe {
        let mut v = id;
        let mut i = 6usize;
        while i > 0 {
            i -= 1;
            B[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
        core::str::from_utf8_unchecked(&B)
    }
}

/// 编号 → 激活码（三层 HMAC 链；工具侧算同一个，设备侧校验）
pub fn code_for(id: u32) -> &'static str {
    static mut BUF: [u8; 16] = [0; 16];
    let k1 = key_for(K1);
    let k2 = key_for(K2);
    let nb = id.to_le_bytes();
    let k3 = key3_for(id);
    let p1 = hmac(&k1, &nb);
    let p2 = hmac(&k2, &p1);
    let p3 = hmac(&k3, &p2);
    unsafe {
        hex16(&p3, &mut BUF);
        core::str::from_utf8_unchecked(&BUF)
    }
}

pub fn check_dev(code: &str) -> bool {
    let mut got = [0u8; 16];
    if !norm(code, &mut got) {
        return false;
    }
    let mut want = [0u8; 16];
    let k1 = key_for(K1);
    let k2 = key_for(K2);
    let id = dev_id();
    let nb = id.to_le_bytes();
    let k3 = key3_for(id);
    let p1 = hmac(&k1, &nb);
    let p2 = hmac(&k2, &p1);
    let p3 = hmac(&k3, &p2);
    hex16(&p3, &mut want);
    let mut eq = 0u8;
    for i in 0..16 {
        eq |= got[i] ^ want[i];
    }
    eq == 0
}

/// EX3 公开段（16 字节 = 32 个 hex），刷机软件读它算解锁码用
pub fn ex3_hex() -> &'static str {
    static mut B: [u8; 32] = [0; 32];
    unsafe {
        for i in 0..16 {
            let hi = (crate::ex3::EX3[i] >> 4) & 0xf;
            let lo = crate::ex3::EX3[i] & 0xf;
            B[i * 2] = if hi < 10 { b'0' + hi } else { b'A' + hi - 10 };
            B[i * 2 + 1] = if lo < 10 { b'0' + lo } else { b'A' + lo - 10 };
        }
        core::str::from_utf8_unchecked(&B)
    }
}
