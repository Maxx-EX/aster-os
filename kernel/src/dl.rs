// Aster Kernel — DL 锁（Device Lock）与开发者测试模式
//
// 三层概念，各管一层，不要混：
//   1. DL 锁      设备锁，默认锁死。底层命令（peek/poke/fmt/刷写）全部拒绝。
//                 解锁靠**持有私钥**，不靠"算得出的一串码"（v1.0.11 安全修复）：
//                   M = "ASTER-DL-UNLOCK-V2|" ‖ EX3 公开段（32 hex）
//                   /dl-unlock.sig 里放 256 字节 RSA-2048 签名（或 512 hex 文本）
//                 旧方案 HMAC(SHA256("ASTER-DL-UNLOCK-V1"‖EX3),"UNLOCK") 已删除：
//                 EX3 是公开值，谁都能算出同一串码，等于没有秘密（SEC-001）。
//   2. Extreme    等同安卓 root。开启前提是 DL 已解，否则不给开。
//   3. 测试模式   开发者编号 + 签名激活，同样是 RSA 验签，不再用 HMAC 链：
//                   M = "ASTER-DL-TEST-V2|" ‖ EX3 公开段 ‖ "|" ‖ 编号十进制
//                   /dl-test.sig 里放 256 字节签名（或 512 hex 文本）
//                 旧的三层 HMAC 链由公开标签 + EX3 + 可见编号派生，不产生秘密（SEC-002）。
#![allow(static_mut_refs)]

use core::arch::asm;

extern "C" {
    fn aster_c_sha256(data: *const u8, len: u64, out: *mut u8);
    fn aster_c_hmac(key: *const u8, klen: u64, data: *const u8, dlen: u64, out: *mut u8);
}

const MSG_UNLOCK: &[u8] = b"ASTER-DL-UNLOCK-V2|";
const MSG_TEST: &[u8] = b"ASTER-DL-TEST-V2|";

pub const SIG_LEN: usize = 256;
/// 签名文件上限：够放下 256 字节裸签名，也够 512 hex + 换行缩进
pub const SIG_FILE_MAX: usize = 1024;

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

// ---------------------------- EX3 公开段 ----------------------------

/// EX3 公开段（16 字节 = 32 个 hex），签名消息里必须带它，签一次只能用在这台机器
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

/// 内核信任的公钥指纹
pub fn fingerprint() -> &'static str {
    crate::dlkey::FINGERPRINT
}

// ---------------------------- 签名校验 ----------------------------

fn hexval(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        _ => b - b'A' + 10,
    }
}

/// 签名文件 → 256 字节。支持裸二进制，也支持 512 个 hex（空白/换行随便加），
/// 这样 `cat dl-unlock.sig` 贴进终端、或用编辑器手敲都是同一条路。
pub fn sig_bytes(raw: &[u8], out: &mut [u8; SIG_LEN]) -> bool {
    if raw.len() == SIG_LEN {
        out.copy_from_slice(raw);
        return true;
    }
    let mut h = [0u8; SIG_LEN * 2];
    let mut n = 0usize;
    for &b in raw {
        match b {
            b' ' | b'\n' | b'\r' | b'\t' => {}
            b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => {
                if n >= h.len() {
                    return false;
                }
                h[n] = b;
                n += 1;
            }
            _ => return false,
        }
    }
    if n != SIG_LEN * 2 {
        return false;
    }
    for i in 0..SIG_LEN {
        out[i] = (hexval(h[i * 2]) << 4) | hexval(h[i * 2 + 1]);
    }
    true
}

/// 公钥验签：rsa_verify_sha256(N, S, SHA256(M))
pub fn verify(msg: &[u8], sig: &[u8; SIG_LEN]) -> bool {
    let mut n = crate::bigint::ZERO;
    let mut s = crate::bigint::ZERO;
    if !crate::bigint::from_be(&crate::dlkey::N, &mut n) {
        return false;
    }
    if !crate::bigint::from_be(sig, &mut s) {
        return false;
    }
    let h = sha256(msg);
    crate::bigint::rsa_verify_sha256(&n, &s, &h)
}

/// 前缀 ‖ EX3[32 hex]，返回有效长度
fn msg_ex3(prefix: &[u8], out: &mut [u8; 96]) -> usize {
    let n = prefix.len();
    out[..n].copy_from_slice(prefix);
    out[n..n + 32].copy_from_slice(ex3_hex().as_bytes());
    n + 32
}

/// 解锁签名：M = "ASTER-DL-UNLOCK-V2|" ‖ EX3
pub fn check_unlock_sig(sig: &[u8; SIG_LEN]) -> bool {
    let mut m = [0u8; 96];
    let n = msg_ex3(MSG_UNLOCK, &mut m);
    verify(&m[..n], sig)
}

/// 测试模式签名：M = "ASTER-DL-TEST-V2|" ‖ EX3 ‖ "|" ‖ 编号（十进制，不补零）
pub fn check_test_sig(id: u32, sig: &[u8; SIG_LEN]) -> bool {
    let mut m = [0u8; 96];
    let mut n = msg_ex3(MSG_TEST, &mut m);
    m[n] = b'|';
    n += 1;
    let mut tmp = [0u8; 10];
    let mut k = 10usize;
    let mut v = id;
    loop {
        k -= 1;
        tmp[k] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    let d = 10 - k;
    m[n..n + d].copy_from_slice(&tmp[k..]);
    verify(&m[..n + d], sig)
}

/// 验签链路自检：固定消息 + 固定签名，不碰本机私钥
pub fn selftest() -> bool {
    verify(crate::dlkey::SELFTEST_MSG, &crate::dlkey::SELFTEST_SIG)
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
