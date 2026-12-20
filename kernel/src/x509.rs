//! Aster Kernel — X.509 证书（够 TLS 用的那部分）
//!
//! 只关心四件事：谁签的（issuer）、签给谁（subject/SAN）、公钥是什么
//! （RSA n/e）、有效期。签名验证走 `bigint` 的 PKCS#1 v1.5。
#![allow(dead_code)]

use crate::bigint;
use crate::der::{self, Tlv};

/// 1.2.840.113549.1.1.11 = sha256WithRSAEncryption
const OID_SHA256_RSA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
/// 1.2.840.113549.1.1.1 = rsaEncryption
const OID_RSA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
/// 1.2.840.10045.4.3.2 = ecdsa-with-SHA256
const OID_ECDSA_SHA256: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
/// 1.2.840.10045.2.1 = id-ecPublicKey
const OID_EC_PUBKEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
/// 2.5.29.17 = subjectAltName
const OID_SAN: [u8; 3] = [0x55, 0x1d, 0x11];
/// 2.5.29.19 = basicConstraints
const OID_BASIC: [u8; 3] = [0x55, 0x1d, 0x13];

pub struct Cert<'a> {
    /// 待签名原文（tbsCertificate 的完整 DER，含 tag/len）
    pub tbs: &'a [u8],
    pub issuer: &'a [u8],
    pub subject: &'a [u8],
    /// subjectPublicKeyInfo 里 BIT STRING 的内容（RSA 的 SEQUENCE{INTEGER n, INTEGER e}）
    pub spki: &'a [u8],
    pub sig_alg: Tlv<'a>,
    pub sig: &'a [u8],
    pub not_before: i64,
    pub not_after: i64,
    pub san: Option<Tlv<'a>>,
    pub is_ca: bool,
}

/// 解析一张 Certificate
pub fn parse<'a>(der_bytes: &'a [u8]) -> Option<Cert<'a>> {
    let (cert, _) = der::one(der_bytes)?;
    if cert.tag != der::TAG_SEQUENCE {
        return None;
    }
    let mut top = der::children(&cert);
    // tbsCertificate 的原始字节要从整个 cert.body 里取：第一项就是它
    let tbs_t = top.next()?;
    // tbsCertificate 是 Certificate.body 的第一项，原始字节 = 头 + 体
    let hdr_len = hdr_len_at(&cert.body[..]);
    let tbs = &cert.body[..hdr_len + tbs_t.body.len()];

    let alg_seq = top.next()?;
    // signatureAlgorithm 是 SEQUENCE{OID, 参数}，真正要比的是里面那个 OID
    let sig_alg = der::children(&alg_seq).next()?;
    let sig_bits = top.next()?;
    let sig = der::bit_bytes(&sig_bits)?;

    // tbs 内部字段
    let mut f = der::children(&tbs_t);
    let first = f.next()?;
    let (serial_t, mut rest_iter) = if der::is_context(first.tag) && first.tag == 0xa0 {
        let second = f.next()?;
        (second, f)
    } else {
        (first, f)
    };
    let _ = der::int_bytes(&serial_t)?;
    let _alg = rest_iter.next()?;
    let issuer_t = rest_iter.next()?;
    let validity_t = rest_iter.next()?;
    let subject_t = rest_iter.next()?;
    let spki_t = rest_iter.next()?;

    let mut v = der::children(&validity_t);
    let nb = der::time_to_unix(&v.next()?)?;
    let na = der::time_to_unix(&v.next()?)?;

    let mut spki_i = der::children(&spki_t);
    let _algid = spki_i.next()?;
    let key_bits = spki_i.next()?;
    let spki = der::bit_bytes(&key_bits)?;

    // 扩展：[3] EXPLICIT Extensions
    let mut san = None;
    let mut is_ca = false;
    while let Some(ext_wrap) = rest_iter.next() {
        if ext_wrap.tag != 0xa3 {
            continue;
        }
        let exts = der::nth(ext_wrap.body, 0)?;
        let mut eit = der::children(&exts);
        while let Some(ext) = eit.next() {
            let mut ei = der::children(&ext);
            let oid = ei.next()?;
            let mut val = ei.next()?;
            if val.tag == 0x01 {
                // critical BOOLEAN 后面才是 OCTET STRING
                val = ei.next()?;
            }
            let inner = der::one(val.body)?.0;
            if der::oid_is(&oid, &OID_SAN) {
                san = Some(inner);
            } else if der::oid_is(&oid, &OID_BASIC) {
                // SEQUENCE { BOOLEAN cA ... }
                if let Some(b) = der::children(&inner).next() {
                    is_ca = b.tag == 0x01 && b.body.first() == Some(&0xff);
                }
            }
        }
    }

    Some(Cert {
        tbs,
        issuer: issuer_t.body,
        subject: subject_t.body,
        spki,
        sig_alg,
        sig,
        not_before: nb,
        not_after: na,
        san,
        is_ca,
    })
}

fn hdr_len_at(b: &[u8]) -> usize {
    if b.len() < 2 { return 2; }
    let first = b[1];
    if first & 0x80 == 0 { 2 } else { 2 + (first & 0x7f) as usize }
}

/// RSA 公钥：n 与 e
pub fn rsa_pub<'a>(spki: &'a [u8]) -> Option<(&'a [u8], u32)> {
    let (seq, _) = der::one(spki)?;
    if seq.tag != der::TAG_SEQUENCE {
        return None;
    }
    let mut it = der::children(&seq);
    let n_t = it.next()?;
    let e_t = it.next()?;
    let n = der::int_bytes(&n_t)?;
    let e_b = der::int_bytes(&e_t)?;
    if e_b.len() > 4 {
        return None;
    }
    let mut e = 0u32;
    for &b in e_b {
        e = (e << 8) | b as u32;
    }
    Some((n, e))
}

/// EC 公钥（P-256）：从 SPKI 的 BIT STRING 里取 04||X||Y
pub fn ec_pub(spki: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    if spki.len() != 65 || spki[0] != 0x04 {
        return None;
    }
    let mut x = [0u8; 32];
    let mut y = [0u8; 32];
    x.copy_from_slice(&spki[1..33]);
    y.copy_from_slice(&spki[33..65]);
    if !crate::p256::on_curve(&x, &y) {
        return None;
    }
    Some((x, y))
}

/// 这张证书的公钥是不是 P-256 EC（决定 TLS 套件与 SKE 验签方式）
pub fn is_ec(c: &Cert<'_>) -> bool {
    ec_pub(c.spki).is_some()
}

/// DER 签名 SEQUENCE { r INTEGER, s INTEGER }
pub fn ecdsa_sig_parts(sig: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    let (seq, _) = der::one(sig)?;
    if seq.tag != der::TAG_SEQUENCE {
        return None;
    }
    let mut it = der::children(&seq);
    let r = der::int_bytes(&it.next()?)?;
    let s = der::int_bytes(&it.next()?)?;
    if r.len() > 32 || s.len() > 32 {
        return None;
    }
    let mut rb = [0u8; 32];
    let mut sb = [0u8; 32];
    rb[32 - r.len()..].copy_from_slice(r);
    sb[32 - s.len()..].copy_from_slice(s);
    Some((rb, sb))
}

/// 用签发者的公钥验这张证书的签名（RSA-SHA256 或 ECDSA-SHA256）
pub fn verify_by(leaf: &Cert<'_>, issuer: &Cert<'_>) -> bool {
    if der::oid_is(&leaf.sig_alg, &OID_ECDSA_SHA256) {
        let (qx, qy) = match ec_pub(issuer.spki) {
            Some(v) => v,
            None => return false,
        };
        let (r, s) = match ecdsa_sig_parts(leaf.sig) {
            Some(v) => v,
            None => return false,
        };
        let hash = crate::dl::sha256(leaf.tbs);
        return crate::p256::ecdsa_verify(&qx, &qy, &hash, &r, &s);
    }
    if !der::oid_is(&leaf.sig_alg, &OID_SHA256_RSA) {
        return false;
    }
    let (n, e) = match rsa_pub(issuer.spki) {
        Some(v) => v,
        None => return false,
    };
    if e != 65537 || n.len() > bigint::BYTES || leaf.sig.len() > bigint::BYTES {
        return false;
    }
    let hash = crate::dl::sha256(leaf.tbs);
    let mut nb = bigint::ZERO;
    let mut sb = bigint::ZERO;
    if !bigint::from_be(n, &mut nb) || !bigint::from_be(leaf.sig, &mut sb) {
        return false;
    }
    bigint::rsa_verify_sha256(&nb, &sb, &hash)
}

/// 有效期是否覆盖 `now`（Unix 秒）
pub fn valid_at(c: &Cert<'_>, now: i64) -> bool { now >= c.not_before && now <= c.not_after }

/// SAN 里的 dNSName 列表里是否含 `host`
pub fn san_matches(c: &Cert<'_>, host: &str) -> bool {
    let san = match c.san {
        Some(t) => t,
        None => return false,
    };
    let mut host_ip = [0u8; 4];
    let has_ip = parse_dotted(host, &mut host_ip);
    let mut names = der::children(&san);
    while let Some(n) = names.next() {
        // GeneralName 的 dNSName 是 [2] IA5String，tag 0x82，body 即字符串
        if n.tag == 0x82 {
            let name = n.body;
            if name == host.as_bytes() {
                return true;
            }
            // 通配符：*.baidu.com 只匹配单层前缀
            if name.len() > 2 && name[0] == b'*' && name[1] == b'.' {
                let suffix = &name[1..];
                let hb = host.as_bytes();
                if hb.len() > suffix.len() && hb.ends_with(suffix) {
                    let pre = &hb[..hb.len() - suffix.len()];
                    if !pre.contains(&b'.') && !pre.is_empty() {
                        return true;
                    }
                }
            }
        }
        // iPAddress 是 [7]，tag 0x87，body 就是 4 字节
        if n.tag == 0x87 {
            if has_ip && n.body == host_ip {
                return true;
            }
        }
    }
    false
}

/// 点分十进制 → 4 字节，给 IP SAN 比对用
fn parse_dotted(h: &str, out: &mut [u8; 4]) -> bool {
    let b = h.as_bytes();
    let mut parts = [0u8; 4];
    let mut n = 0usize;
    let mut v = 0u32;
    let mut digits = 0u32;
    for &c in b {
        if c == b'.' {
            if digits == 0 || n >= 3 { return false; }
            parts[n] = v as u8;
            n += 1;
            v = 0;
            digits = 0;
        } else if c.is_ascii_digit() {
            v = v * 10 + (c - b'0') as u32;
            digits += 1;
            if v > 255 { return false; }
        } else {
            return false;
        }
    }
    if digits == 0 || n != 3 { return false; }
    parts[3] = v as u8;
    out.copy_from_slice(&parts);
    true
}

/// 取证书里的 CN（调试输出用）
pub fn common_name<'a>(name_body: &'a [u8], out: &mut [u8]) -> usize {
    let cn = match der::rdn_attr(name_body, &[0x03]) {
        Some(v) => v,
        None => return 0,
    };
    let n = cn.len().min(out.len());
    out[..n].copy_from_slice(&cn[..n]);
    n
}
