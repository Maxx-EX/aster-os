//! Aster Kernel — TLS 基础件（阶段一）
//!
//! 依赖顺序：SHA-256（内核 C 侧）→ 大整数模幂 → PKCS#1 v1.5 验签
//! → AES-128-CBC 解记录 → 握手状态机。这一层先立前三样。
//!
//! 两条离线向量自检，过了才谈握手——否则握手失败分不清是数学错还是报文错：
//!   1) RSA-2048 / SHA-256 验签（宿主 openssl 签 `hello aster`）
//!   2) AES-128-CBC 解一段带 PKCS#7 填充的记录
//!
//! AES 放在 C 侧（`kernel/c/aes128.c`）：内核已经有一整套 C 实现的哈希，
//! 同一处放加密原语，宿主可用 gcc 直接对 NIST 向量验，比在 no_std 里
//! 反复烧镜像调试快得多。
#![allow(dead_code)]

use crate::bigint;
use crate::tls_vec;

extern "C" {
    fn aster_aes128_cbc_decrypt(
        out: *mut u8,
        input: *const u8,
        len: usize,
        key: *const u8,
        iv: *const u8,
    ) -> i32;
}

pub struct SelfTest {
    pub rsa_ok: bool,
    pub aes_ok: bool,
    pub rsa_ms: u64,
    pub aes_ms: u64,
}

/// 供握手用的是这一对：向量里的模数不参与，真实证书的模数由 DER 解析给出
pub fn rsa_verify(n_der: &[u8], sig_der: &[u8], hash: &[u8; 32]) -> bool {
    if n_der.len() > bigint::BYTES || sig_der.len() > bigint::BYTES {
        return false;
    }
    let mut n = bigint::ZERO;
    let mut sig = bigint::ZERO;
    if !bigint::from_be(n_der, &mut n) || !bigint::from_be(sig_der, &mut sig) {
        return false;
    }
    bigint::rsa_verify_sha256(&n, &sig, hash)
}

pub fn aes_cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], buf: &mut [u8]) -> Option<usize> {
    let n = unsafe {
        aster_aes128_cbc_decrypt(
            buf.as_mut_ptr(),
            buf.as_ptr(),
            buf.len(),
            key.as_ptr(),
            iv.as_ptr(),
        )
    };
    if n < 0 { None } else { Some(n as usize) }
}

pub fn selftest() -> SelfTest {
    // RSA：先自己算一遍消息哈希，再验签名，顺带把 SHA-256 也串上
    let t0 = crate::timer::now_ms();
    let hash = crate::dl::sha256(tls_vec::RSA_MSG);
    let rsa_ok = hash == tls_vec::RSA_MSG_HASH
        && rsa_verify(&tls_vec::RSA_N, &tls_vec::RSA_SIG, &hash);
    let rsa_ms = crate::timer::now_ms().saturating_sub(t0);

    let t1 = crate::timer::now_ms();
    let mut buf = [0u8; 16];
    buf.copy_from_slice(&tls_vec::AES_CT);
    let aes_ok = match aes_cbc_decrypt(&tls_vec::AES_KEY, &tls_vec::AES_IV, &mut buf) {
        Some(n) => n == tls_vec::AES_PT_LEN && buf == tls_vec::AES_PT,
        None => false,
    };
    let aes_ms = crate::timer::now_ms().saturating_sub(t1);

    SelfTest { rsa_ok, aes_ok, rsa_ms, aes_ms }
}
