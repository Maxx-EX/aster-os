//! Aster Kernel — 大整数（只做 RSA 公钥运算要用的那点）
//!
//! TLS 的证书链和 RSA 密钥交换只需要 **公钥** 运算：x^e mod n，e 固定 65537。
//! 也就是 17 次模乘，不需要私钥、不需要 Montgomery，更不需要常数时间——
//! 攻击者能测的只有公开数据。所以这里走最直白的实现：
//!   mul（64×64 位 → 128 limb）→ 逐位长除求余 → 平方乘。
//! 2048 位一次模乘约 4096 bit × 128 limb 的减法，微秒级，够用。
#![allow(dead_code)]

use core::cmp::Ordering;

pub const LIMBS: usize = 64; // 64 × 32 = 2048 bit
pub const BYTES: usize = LIMBS * 4;

pub type Big = [u32; LIMBS];
pub type Wide = [u32; LIMBS * 2];

pub const ZERO: Big = [0u32; LIMBS];

/// 大端字节 → limb（右对齐）。超长返回 false。
pub fn from_be(b: &[u8], out: &mut Big) -> bool {
    if b.len() > BYTES {
        return false;
    }
    *out = ZERO;
    for (i, &v) in b.iter().rev().enumerate() {
        out[i / 4] |= (v as u32) << ((i % 4) * 8);
    }
    true
}

/// limb → 大端字节（定长 BYTES）
pub fn to_be(a: &Big, out: &mut [u8; BYTES]) {
    for i in 0..BYTES {
        out[BYTES - 1 - i] = (a[i / 4] >> ((i % 4) * 8)) as u8;
    }
}

pub fn is_zero(a: &Big) -> bool {
    a.iter().all(|&x| x == 0)
}

pub fn cmp(a: &Big, b: &Big) -> Ordering {
    for i in (0..LIMBS).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

/// a -= b（假定 a >= b）
fn sub(a: &mut Big, b: &Big) {
    let mut borrow = 0u64;
    for i in 0..LIMBS {
        let d = (a[i] as u64).wrapping_sub(b[i] as u64).wrapping_sub(borrow);
        a[i] = d as u32;
        borrow = (d >> 63) & 1;
    }
}

/// 128 limb 乘积
pub fn mul(a: &Big, b: &Big) -> Wide {
    let mut out: Wide = [0u32; LIMBS * 2];
    for i in 0..LIMBS {
        if a[i] == 0 {
            continue;
        }
        let mut carry = 0u64;
        for j in 0..LIMBS {
            let t = (a[i] as u64) * (b[j] as u64) + (out[i + j] as u64) + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        out[i + LIMBS] = carry as u32;
    }
    out
}

/// num 除以 m 的余数：被除数按位从左往右挪进一个 128 limb 的余数寄存器。
/// 余数用满宽（不是 64 limb）是因为 2048 位模数最高位为 1 时，
/// 余数移一位就够 2^2048，窄寄存器会把这一位丢掉，商立刻算错。
pub fn rem(num: &Wide, m: &Big) -> Big {
    let mut mw: Wide = [0u32; LIMBS * 2];
    mw[..LIMBS].copy_from_slice(m);
    let mut r: Wide = [0u32; LIMBS * 2];
    for bit in (0..LIMBS * 64).rev() {
        // r <<= 1（整宽移位）
        let mut carry = 0u32;
        for l in 0..LIMBS * 2 {
            let nc = r[l] >> 31;
            r[l] = (r[l] << 1) | carry;
            carry = nc;
        }
        let w = bit / 32;
        let bpos = bit % 32;
        r[0] |= (num[w] >> bpos) & 1;
        if cmp_wide(&r, &mw) != Ordering::Less {
            sub_wide(&mut r, &mw);
        }
    }
    let mut out = ZERO;
    out.copy_from_slice(&r[..LIMBS]);
    out
}

fn cmp_wide(a: &Wide, b: &Wide) -> Ordering {
    for i in (0..LIMBS * 2).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn sub_wide(a: &mut Wide, b: &Wide) {
    let mut borrow = 0u64;
    for i in 0..LIMBS * 2 {
        let d = (a[i] as u64).wrapping_sub(b[i] as u64).wrapping_sub(borrow);
        a[i] = d as u32;
        borrow = (d >> 63) & 1;
    }
}

pub fn modmul(a: &Big, b: &Big, m: &Big) -> Big {
    rem(&mul(a, b), m)
}

/// base^65537 mod m（RSA 公钥指数固定 e=65537 = 2^16+1）
pub fn modpow_65537(base: &Big, m: &Big) -> Big {
    let mut x = *base;
    for _ in 0..16 {
        x = modmul(&x, &x, m);
    }
    modmul(&x, base, m)
}

// ---------------- PKCS#1 v1.5（SHA-256） --------------

/// SHA-256 的 DigestInfo 前缀（RFC 8017 A.2.4）
const SHA256_DIGEST_INFO: [u8; 19] = [
    0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01,
    0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20,
];

/// 验一条 SHA-256 / RSA PKCS#1 v1.5 签名：sig^e mod n 应等于
/// 00 01 FF..FF 00 || DigestInfo || hash
pub fn rsa_verify_sha256(n: &Big, sig: &Big, hash: &[u8; 32]) -> bool {
    if is_zero(sig) || cmp(sig, n) != Ordering::Less {
        return false;
    }
    let em = modpow_65537(sig, n);
    let mut bytes = [0u8; BYTES];
    to_be(&em, &mut bytes);
    // 找前导 00 01，然后一串 FF，再 00
    if bytes[0] != 0x00 || bytes[1] != 0x01 {
        return false;
    }
    let mut i = 2;
    while i < BYTES && bytes[i] == 0xff {
        i += 1;
    }
    if i < 10 || i >= BYTES || bytes[i] != 0x00 {
        return false; // 填充至少 8 字节 FF，这里放宽到 10 起
    }
    i += 1;
    let tail = BYTES - i;
    if tail != SHA256_DIGEST_INFO.len() + 32 {
        return false;
    }
    if bytes[i..i + SHA256_DIGEST_INFO.len()] != SHA256_DIGEST_INFO {
        return false;
    }
    let d = &bytes[i + SHA256_DIGEST_INFO.len()..];
    let mut diff = 0u8;
    for k in 0..32 {
        diff |= d[k] ^ hash[k];
    }
    diff == 0
}

/// 供自检输出用：把 Big 压成短十六进制
pub fn hex_short(a: &Big, out: &mut [u8]) -> usize {
    let mut bytes = [0u8; BYTES];
    to_be(a, &mut bytes);
    let mut start = 0;
    while start + 1 < BYTES && bytes[start] == 0 {
        start += 1;
    }
    let mut n = 0;
    for &b in &bytes[start..] {
        if n + 2 > out.len() {
            break;
        }
        let hi = b >> 4;
        let lo = b & 0xf;
        out[n] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
        out[n + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
        n += 2;
    }
    n
}
