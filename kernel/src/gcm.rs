//! Aster Kernel — AES-128-GCM（TLS 1.2 记录层用）
//!
//! GHASH 走 128 位移位乘，CTR 从 J0+1 开始；AES 块复用 C 侧 AES-128 的 CBC
//! 实现（零 IV、单块 = ECB），不另写一份轮函数。
#![allow(dead_code)]

use crate::tls;

/// AES-128 单块加密
fn aes_block(key: &[u8; 16], input: &[u8; 16], out: &mut [u8; 16]) {
    let iv = [0u8; 16];
    let mut b = *input;
    let _ = tls::aes_cbc_encrypt(key, &iv, &mut b);
    *out = b;
}

fn xor(a: &mut [u8; 16], b: &[u8; 16]) {
    for i in 0..16 {
        a[i] ^= b[i];
    }
}

/// GF(2^128) 乘：右移、按 H 的最高位折减（R = 0xe1 << 120）
fn gf_mul(x: &mut [u8; 16], h: &[u8; 16]) {
    let mut z = [0u8; 16];
    let mut v = *h;
    for i in 0..128 {
        let bit = (x[i / 8] >> (7 - (i % 8))) & 1;
        if bit == 1 {
            xor(&mut z, &v);
        }
        let lsb = v[15] & 1;
        // v >>= 1
        let mut carry = 0u8;
        for j in 0..16 {
            let c = v[j] & 1;
            v[j] = (v[j] >> 1) | (carry << 7);
            carry = c;
        }
        if lsb == 1 {
            v[0] ^= 0xe1;
        }
    }
    *x = z;
}

fn ghash_mul(h: &[u8; 16], y: &mut [u8; 16], block: &[u8; 16]) {
    xor(y, block);
    gf_mul(y, h);
}

fn ghash(h: &[u8; 16], aad: &[u8], data: &[u8], out: &mut [u8; 16]) {
    let mut y = [0u8; 16];
    let mut i = 0;
    while i < aad.len() {
        let mut b = [0u8; 16];
        let n = (aad.len() - i).min(16);
        b[..n].copy_from_slice(&aad[i..i + n]);
        ghash_mul(h, &mut y, &b);
        i += 16;
    }
    i = 0;
    while i < data.len() {
        let mut b = [0u8; 16];
        let n = (data.len() - i).min(16);
        b[..n].copy_from_slice(&data[i..i + n]);
        ghash_mul(h, &mut y, &b);
        i += 16;
    }
    let mut lenb = [0u8; 16];
    let ab = (aad.len() as u64).wrapping_mul(8);
    let db = (data.len() as u64).wrapping_mul(8);
    lenb[..8].copy_from_slice(&ab.to_be_bytes());
    lenb[8..].copy_from_slice(&db.to_be_bytes());
    ghash_mul(h, &mut y, &lenb);
    *out = y;
}

fn inc32(c: &mut [u8; 16]) {
    for i in (12..16).rev() {
        c[i] = c[i].wrapping_add(1);
        if c[i] != 0 {
            break;
        }
    }
}

/// 加密：输出密文与 16 字节 tag（明文长度任意）
pub fn seal(key: &[u8; 16], nonce: &[u8; 12], aad: &[u8], plain: &[u8], out: &mut [u8], tag: &mut [u8; 16]) {
    let mut h = [0u8; 16];
    aes_block(key, &[0u8; 16], &mut h);
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    let mut ctr = j0;
    let mut ks = [0u8; 16];
    for i in 0..plain.len() {
        if i % 16 == 0 {
            inc32(&mut ctr);
            aes_block(key, &ctr, &mut ks);
        }
        out[i] = plain[i] ^ ks[i % 16];
    }
    let mut gh = [0u8; 16];
    ghash(&h, aad, out, &mut gh);
    let mut ej0 = [0u8; 16];
    aes_block(key, &j0, &mut ej0);
    for i in 0..16 {
        tag[i] = gh[i] ^ ej0[i];
    }
}

/// 解密并校验 tag；失败返回 false，明文写回 out
pub fn open(key: &[u8; 16], nonce: &[u8; 12], aad: &[u8], ct: &[u8], tag: &[u8; 16], out: &mut [u8]) -> bool {
    let mut h = [0u8; 16];
    aes_block(key, &[0u8; 16], &mut h);
    let mut gh = [0u8; 16];
    ghash(&h, aad, ct, &mut gh);
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    let mut ej0 = [0u8; 16];
    aes_block(key, &j0, &mut ej0);
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= (gh[i] ^ ej0[i]) ^ tag[i];
    }
    if diff != 0 {
        return false;
    }
    let mut ctr = j0;
    let mut ks = [0u8; 16];
    for i in 0..ct.len() {
        if i % 16 == 0 {
            inc32(&mut ctr);
            aes_block(key, &ctr, &mut ks);
        }
        if i < out.len() { out[i] = ct[i] ^ ks[i % 16]; }
    }
    true
}


