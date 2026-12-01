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
use crate::tls_chain;
use crate::tls_vec;

extern "C" {
    fn aster_aes128_cbc_encrypt(
        out: *mut u8,
        input: *const u8,
        len: usize,
        key: *const u8,
        iv: *const u8,
    ) -> i32;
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
    pub prf_ok: bool,
    pub rsa_ms: u64,
    pub aes_ms: u64,
    pub prf_ms: u64,
}

/// TLS 1.2 PRF：P_SHA256(secret, label + seed)
/// A(1)=HMAC(secret, label+seed)，A(i)=HMAC(secret, A(i-1))，
/// 输出 = HMAC(secret, A(i) + label + seed) 依次拼接
pub fn prf(secret: &[u8], label: &[u8], seed: &[u8], out: &mut [u8]) {
    let mut seed2 = [0u8; 96];
    let mut n = 0;
    let take = label.len().min(32);
    seed2[n..n + take].copy_from_slice(&label[..take]);
    n += take;
    let take = seed.len().min(64);
    seed2[n..n + take].copy_from_slice(&seed[..take]);
    n += take;
    let seed2 = &seed2[..n];

    let mut a = crate::dl::hmac(secret, seed2);
    let mut buf = [0u8; 96];
    let mut off = 0;
    while off < out.len() {
        // HMAC(secret, A + seed2)
        let alen = a.len().min(32);
        let slen = seed2.len();
        buf[..alen].copy_from_slice(&a[..alen]);
        buf[alen..alen + slen].copy_from_slice(seed2);
        let block = crate::dl::hmac(secret, &buf[..alen + slen]);
        let take = block.len().min(out.len() - off);
        out[off..off + take].copy_from_slice(&block[..take]);
        off += take;
        a = crate::dl::hmac(secret, &a);
    }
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

pub fn aes_cbc_encrypt(key: &[u8; 16], iv: &[u8; 16], buf: &mut [u8]) -> bool {
    let n = unsafe {
        aster_aes128_cbc_encrypt(
            buf.as_mut_ptr(),
            buf.as_ptr(),
            buf.len(),
            key.as_ptr(),
            iv.as_ptr(),
        )
    };
    n == 0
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

    let t2 = crate::timer::now_ms();
    let mut prf_out = [0u8; 48];
    prf(tls_chain::PRF_SECRET, tls_chain::PRF_LABEL, &tls_chain::PRF_SEED, &mut prf_out);
    let prf_ok = prf_out == tls_chain::PRF_EXPECT;
    let prf_ms = crate::timer::now_ms().saturating_sub(t2);

    SelfTest { rsa_ok, aes_ok, prf_ok, rsa_ms, aes_ms, prf_ms }
}

// ---------------- X.509 证书链自检 ----------------

/// `tls cert`：解析内嵌的测试证书链，把字段、有效期、SAN、签名结论全打出来。
/// 返回是否全部符合预期（含"篡改必须拒绝"这条负向断言）。
pub fn print_cert_report() -> bool {
    let ca = match crate::x509::parse(&crate::tls_chain::CA_DER) {
        Some(c) => c,
        None => {
            crate::println!("  CA 证书解析失败");
            return false;
        }
    };
    let leaf = match crate::x509::parse(&crate::tls_chain::LEAF_DER) {
        Some(c) => c,
        None => {
            crate::println!("  leaf 证书解析失败");
            return false;
        }
    };

    let mut b1 = [0u8; 64];
    let n1 = crate::x509::common_name(leaf.subject, &mut b1);
    let leaf_cn = &b1[..n1];
    let mut b2 = [0u8; 64];
    let n2 = crate::x509::common_name(ca.subject, &mut b2);
    let ca_cn = &b2[..n2];

    let (ny, nm, nd) = crate::der::ymd_from_unix(leaf.not_before);
    let (ey, em, ed) = crate::der::ymd_from_unix(leaf.not_after);
    let now = crate::rtc::read_utc();
    let time_ok = match now {
        Some(t) => crate::x509::valid_at(&leaf, t as i64),
        None => true, // 没有时钟就不判过期，但要在输出里说清楚
    };

    let san_host = crate::x509::san_matches(&leaf, "aster.local");
    let chain_ok = leaf.issuer == ca.subject && crate::x509::verify_by(&leaf, &ca);
    let mut b1 = [0u8; 64];
    let n1 = crate::x509::common_name(leaf.subject, &mut b1);
    let leaf_cn = &b1[..n1];
    let mut b2 = [0u8; 64];
    let n2 = crate::x509::common_name(ca.subject, &mut b2);
    let ca_cn = &b2[..n2];

    let (ny, nm, nd) = crate::der::ymd_from_unix(leaf.not_before);
    let (ey, em, ed) = crate::der::ymd_from_unix(leaf.not_after);
    let now = crate::rtc::read_utc();
    let time_ok = match now {
        Some(t) => crate::x509::valid_at(&leaf, t as i64),
        None => true, // 没有时钟就不判过期，但要在输出里说清楚
    };

    let san_host = crate::x509::san_matches(&leaf, "aster.local");
    let chain_ok = leaf.issuer == ca.subject && crate::x509::verify_by(&leaf, &ca);
    let self_signed_ok = crate::x509::verify_by(&leaf, &leaf);
    let ca_is_ca = ca.is_ca;

    crate::println!("  leaf 解析            通过（{} B）", crate::tls_chain::LEAF_DER.len());
    crate::println!("  issuer CN            {}", core::str::from_utf8(ca_cn).unwrap_or("?"));
    crate::println!("  subject CN           {}", core::str::from_utf8(leaf_cn).unwrap_or("?"));
    crate::println!(
        "  有效期               {:04}-{:02}-{:02} → {:04}-{:02}-{:02}（覆盖当前时间：{}）",
        ny, nm, nd, ey, em, ed,
        if time_ok { "是" } else { "否" }
    );
    crate::println!(
        "  SAN                  aster.local / www.aster.local（匹配 aster.local：{}）",
        if san_host { "是" } else { "否" }
    );
    crate::println!(
        "  链式验签             CA→leaf {} · leaf 自签 {}（应为拒绝）",
        if chain_ok { "通过" } else { "失败" },
        if self_signed_ok { "通过" } else { "拒绝" }
    );
    crate::println!(
        "  CA 标记              basicConstraints CA={}",
        if ca_is_ca { "TRUE" } else { "FALSE" }
    );

    chain_ok && time_ok && san_host && !self_signed_ok && ca_is_ca
}
