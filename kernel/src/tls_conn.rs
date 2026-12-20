//! Aster Kernel — TLS 1.2 客户端（ECDHE_RSA_AES128_GCM_SHA256，RSA 套件兜底）
//!
//! 默认走 ECDHE + AES-GCM（P-256），证书链支持公网 RSA 链并钉住内嵌根。
//! 选它不是为了先进，而是内核里已经有 RSA 验签、AES-CBC、PRF 三块基础件，
//! 拼起来能真跑；ECDHE 要椭圆曲线，得另开一轮。
//!
//! 流程：ClientHello → ServerHello / Certificate / ServerHelloDone →
//! ClientKeyExchange（48 字节预主密钥用服务端 RSA 公钥加密）→ ChangeCipherSpec →
//! Finished（PRF + 握手抄本哈希）→ 应用数据。
//!
//! 信任：只认内嵌的 `tls_chain::CA_DER`（Aster Test Root CA）。
//! 别的证书链一律拒绝并在页面上说清楚——不做"点了继续"的假安全。
#![allow(static_mut_refs, dead_code)]

use crate::bigint;
use crate::tls_chain;

const REC_MAX: usize = 8192;
/// TLS 调试打印开关（正式运行保持关闭，终端不刷内核日志）
const DBG: bool = false;
const IN_MAX: usize = 8192;
const HS_MAX: usize = 8192;
const OUT_MAX: usize = 4096;

static mut IN: [u8; IN_MAX] = [0; IN_MAX];
static mut SCR: [u8; REC_MAX] = [0; REC_MAX];
static mut MB: [u8; REC_MAX + 16] = [0; REC_MAX + 16];
static mut INL: usize = 0;
static mut INP: usize = 0;

static mut CR: [u8; 32] = [0; 32];
static mut SRAND: [u8; 32] = [0; 32];
static mut MASTER: [u8; 48] = [0; 48];
static mut CKEY: [u8; 16] = [0; 16];
static mut SKEY: [u8; 16] = [0; 16];
static mut CMAC: [u8; 32] = [0; 32];
static mut SMAC: [u8; 32] = [0; 32];
static mut CSEQ: u64 = 0;
static mut SSEQ: u64 = 0;
static mut SUITE: u16 = 0;
static mut IS_GCM: bool = false;
static mut CSALT: [u8; 4] = [0; 4];
static mut SSALT: [u8; 4] = [0; 4];
static mut SKE_PARAMS: [u8; 160] = [0; 160];
static mut SKE_PARAMSN: usize = 0;
static mut SKE_SIG: [u8; 512] = [0; 512];
static mut SKE_SIGN: usize = 0;
static mut CLI_PRIV: [u8; 32] = [0; 32];
static mut CLI_PUB: [u8; 64] = [0; 64];

static mut TRANSCRIPT: [u8; HS_MAX] = [0; HS_MAX];
static mut TRN: usize = 0;

static mut LEAF: [u8; 4096] = [0; 4096];
static mut LEAFN: usize = 0;
static mut CHAIN: [[u8; 4096]; 4] = [[0; 4096]; 4];
static mut CHAINLEN: [usize; 4] = [0; 4];
static mut NCHAIN: usize = 0;
static mut EMS: bool = false;
static mut IS_ECDSA: bool = false;
static mut LEAF_EC: [u8; 64] = [0; 64];

static mut PLAIN: [u8; 65536] = [0; 65536];
// 单条 TLS 记录明文上限 16 KiB，这里按上限开缓冲（原来只有 1200 B，
// 大页面每条记录被截断，正文直接烂掉）
static mut RECOUT: [u8; 16384] = [0; 16384];
static mut PLAINN: usize = 0;

extern "C" {
    fn aster_aes128_cbc_encrypt(
        out: *mut u8,
        input: *const u8,
        len: usize,
        key: *const u8,
        iv: *const u8,
    ) -> i32;
}

fn crt(i: usize) -> &'static [u8] {
    unsafe { &CHAIN[i][..CHAINLEN[i]] }
}

fn rng_seed() {
    unsafe {
        let mut s = crate::timer::now_ms() ^ (crate::timer::freq_hz() as u64) << 17;
        s ^= 0x9e37_79b9_7f4a_7c15;
        if s == 0 { s = 0x1234_5678_9abc_def0; }
        RNG = s;
    }
}

static mut RNG: u64 = 0;

fn rnd() -> u8 {
    unsafe {
        // xorshift64*：够用，不当密码学随机数吹
        let mut x = RNG;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        RNG = x;
        ((x.wrapping_mul(0x2545_f491_4f6c_dd1d)) >> 56) as u8
    }
}

fn rnd_fill(out: &mut [u8]) {
    for b in out.iter_mut() {
        *b = rnd();
    }
}

/// 本地 PRF（tls::prf 的缓冲只够 96 字节 seed，握手要 64 字节 seed + 标签，另写一份）
fn prf(secret: &[u8], label: &[u8], seed: &[u8], out: &mut [u8]) {
    let mut buf = [0u8; 160];
    let mut base = [0u8; 96];
    let n = label.len().min(32);
    base[..n].copy_from_slice(&label[..n]);
    let m = seed.len().min(64);
    base[n..n + m].copy_from_slice(&seed[..m]);
    let base = &base[..n + m];

    let mut a = crate::dl::hmac(secret, base);
    let mut off = 0usize;
    while off < out.len() {
        buf[..32].copy_from_slice(&a);
        buf[32..32 + base.len()].copy_from_slice(base);
        let block = crate::dl::hmac(secret, &buf[..32 + base.len()]);
        let take = block.len().min(out.len() - off);
        out[off..off + take].copy_from_slice(&block[..take]);
        off += take;
        a = crate::dl::hmac(secret, &a);
    }
}

fn set_srand(b: &[u8]) {
    unsafe {
        let n = b.len().min(32);
        SRAND[..n].copy_from_slice(&b[..n]);
    }
}

fn transcript_add(b: &[u8]) {
    unsafe {
        let take = b.len().min(HS_MAX - TRN);
        TRANSCRIPT[TRN..TRN + take].copy_from_slice(&b[..take]);
        TRN += take;
    }
}

fn transcript_hash() -> [u8; 32] {
    unsafe { crate::dl::sha256(&TRANSCRIPT[..TRN]) }
}

/// 确保缓冲里有至少 need 字节；返回 false 表示超时或断链
fn fill(need: usize, timeout_ms: u64) -> bool {
    let t0 = crate::timer::now_ms();
    unsafe {
        while INL - INP < need {
            let mut tmp = [0u8; 2048];
            let r = crate::net::tcp_read(&mut tmp, timeout_ms);
            if r < 0 {
                return false;
            }
            if r == 0 && crate::timer::now_ms().saturating_sub(t0) > timeout_ms {
                return false;
            }
            if r > 0 {
                let room = IN_MAX - INL;
                if room == 0 {
                    // 读游标后的空间搬回开头
                    let live = INL - INP;
                    IN.copy_within(INP..INL, 0);
                    INL = live;
                    INP = 0;
                }
                let room = IN_MAX - INL;
                if room == 0 {
                    return false;
                }
                let take = (r as usize).min(room);
                IN[INL..INL + take].copy_from_slice(&tmp[..take]);
                INL += take;
            }
        }
    }
    true
}

/// 收一条记录：返回 (类型, 载荷长度)，载荷留在 IN 里，由调用方取走
fn read_record(timeout_ms: u64) -> Option<(u8, usize)> {
    unsafe {
        if !fill(5, timeout_ms) {
            return None;
        }
        let hdr = [IN[INP], IN[INP + 1], IN[INP + 2], IN[INP + 3], IN[INP + 4]];
        let len = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;
        if len > REC_MAX {
            return None;
        }
        if !fill(5 + len, timeout_ms) {
            return None;
        }
        INP += 5;
        Some((hdr[0], len))
    }
}

fn take(len: usize) -> &'static [u8] {
    unsafe {
        let a = INP;
        INP += len;
        &IN[a..a + len]
    }
}

fn write_record(ty: u8, payload: &[u8]) -> bool {
    let mut hdr = [0u8; 5];
    hdr[0] = ty;
    hdr[1] = 0x03;
    hdr[2] = 0x03;
    let l = payload.len() as u16;
    hdr[3] = (l >> 8) as u8;
    hdr[4] = l as u8;
    crate::net::tcp_write(&hdr) && crate::net::tcp_write(payload)
}

fn record_encrypt(ty: u8, key: &[u8; 16], mac_key: &[u8; 32], seq: u64, data: &[u8]) -> usize {
    if unsafe { IS_GCM } {
        let mut exp = [0u8; 8];
        exp.copy_from_slice(&seq.to_be_bytes());
        let mut nonce = [0u8; 12];
        unsafe { nonce[..4].copy_from_slice(&CSALT); }
        nonce[4..].copy_from_slice(&exp);
        let mut aad = [0u8; 13];
        aad[..8].copy_from_slice(&seq.to_be_bytes());
        aad[8] = ty;
        aad[9] = 0x03;
        aad[10] = 0x03;
        let dl = data.len() as u16;
        aad[11] = (dl >> 8) as u8;
        aad[12] = dl as u8;
        let mut ct = [0u8; 1200];
        let mut tag = [0u8; 16];
        crate::gcm::seal(key, &nonce, &aad, data, &mut ct[..data.len()], &mut tag);
        let mut hdr = [0u8; 5];
        hdr[0] = ty;
        hdr[1] = 0x03;
        hdr[2] = 0x03;
        let l = (8 + data.len() + 16) as u16;
        hdr[3] = (l >> 8) as u8;
        hdr[4] = l as u8;
        return if crate::net::tcp_write(&hdr)
            && crate::net::tcp_write(&exp)
            && crate::net::tcp_write(&ct[..data.len()])
            && crate::net::tcp_write(&tag)
        { 8 + data.len() + 16 } else { 0 };
    }
    // seq || type || ver || len || data 的 HMAC，再接明文做 AES-CBC
    let mbuf = unsafe { &mut MB[..] };
    mbuf[0..8].copy_from_slice(&seq.to_be_bytes());
    mbuf[8] = ty;
    mbuf[9] = 0x03;
    mbuf[10] = 0x03;
    let dl = data.len() as u16;
    mbuf[11] = (dl >> 8) as u8;
    mbuf[12] = dl as u8;
    mbuf[13..13 + data.len()].copy_from_slice(data);
    let mac = crate::dl::hmac(mac_key, &mbuf[..13 + data.len()]);

    let mut plain = [0u8; 1088];
    // OpenSSL(3.x) 拼装型 CBC 密码：明文排布是 data || MAC(32) || padding
    plain[..data.len()].copy_from_slice(data);
    plain[data.len()..data.len() + 32].copy_from_slice(&mac);
    let used = 32 + data.len();
    // PKCS#7 一定补：正好整块时再补一整块（16 字节，值 15）
    let padded = (used / 16 + 1) * 16;
    let pad = (padded - used) as u8;
    // TLS 填充：每字节写"填充长度（不含末字节自己）"，即总填充 N 字节全写 N-1
    for i in used..padded {
        plain[i] = pad - 1;
    }
    let iv = [rnd(), rnd(), rnd(), rnd(), rnd(), rnd(), rnd(), rnd(),
              rnd(), rnd(), rnd(), rnd(), rnd(), rnd(), rnd(), rnd()];
    let mut ct = [0u8; 1088];
    unsafe {
        if aster_aes128_cbc_encrypt(ct.as_mut_ptr(), plain.as_ptr(), padded, key.as_ptr(), iv.as_ptr()) != 0 {
            return 0;
        }
    }
    if DBG {
    crate::print!("[PL] ");
    for b in plain[..padded].iter() { crate::print!("{:02x}", *b); }
    crate::print!("\n[IV] ");
    for b in iv.iter() { crate::print!("{:02x}", *b); }
    crate::print!("\n");
    crate::print!("[REC{}] ", ty);
    for b in iv.iter() { crate::print!("{:02x}", *b); }
    for b in ct[..padded].iter() { crate::print!("{:02x}", *b); }
    crate::print!("\n");
    {
        let mut back = [0u8; 1088];
        back[..padded].copy_from_slice(&ct[..padded]);
        let n = crate::tls::aes_cbc_decrypt(key, &iv, &mut back[..padded]);
        match n {
            Some(n) => {
                crate::print!("[SELF] n={} eq={} padlast={}\n", n as u8, if back[..padded] == plain[..padded] { 1u8 } else { 0u8 }, back[padded - 1]);
            }
            None => crate::print!("[SELF] fail tail={:02x} head={:02x}{:02x}\n", back[padded - 1], back[0], back[1]),
        }
    }
    }
    let total = 16 + padded;
    let mut hdr = [0u8; 5];
    hdr[0] = ty;
    hdr[1] = 0x03;
    hdr[2] = 0x03;
    hdr[3] = ((16 + padded) >> 8) as u8;
    hdr[4] = (16 + padded) as u8;
    if !crate::net::tcp_write(&hdr) || !crate::net::tcp_write(&iv) || !crate::net::tcp_write(&ct[..padded]) {
        return 0;
    }
    total
}

/// 解一条记录，成功返回载荷长度；失败 -1
fn record_decrypt(ty: u8, key: &[u8; 16], mac_key: &[u8; 32], seq: u64, raw: &[u8], out: &mut [u8]) -> i32 {
    if unsafe { IS_GCM } {
        if raw.len() < 24 {
            return -1;
        }
        let ctlen = raw.len() - 24;
        let mut nonce = [0u8; 12];
        unsafe { nonce[..4].copy_from_slice(&SSALT); }
        nonce[4..].copy_from_slice(&raw[..8]);
        let mut aad = [0u8; 13];
        aad[..8].copy_from_slice(&seq.to_be_bytes());
        aad[8] = ty;
        aad[9] = 0x03;
        aad[10] = 0x03;
        aad[11] = ((ctlen as u16) >> 8) as u8;
        aad[12] = ctlen as u8;
        let mut tag = [0u8; 16];
        tag.copy_from_slice(&raw[8 + ctlen..]);
        if !crate::gcm::open(key, &nonce, &aad, &raw[8..8 + ctlen], &tag, out) {
            return -1;
        }
        return ctlen as i32;
    }
    if raw.len() < 32 || (raw.len() % 16) != 0 {
        return -1;
    }
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&raw[..16]);
    let body = &raw[16..];
    if body.len() > REC_MAX {
        return -1;
    }
    let buf = unsafe { &mut SCR[..] };
    buf[..body.len()].copy_from_slice(body);
    let n = match crate::tls::aes_cbc_decrypt(key, &iv, &mut buf[..body.len()]) {
        Some(n) => n,
        None => return -1,
    };
    if n < 32 {
        return -1;
    }
    let dlen = n - 32;
    let data = &buf[..dlen];
    let got_mac = &buf[dlen..n];
    let mbuf = unsafe { &mut MB[..] };
    mbuf[0..8].copy_from_slice(&seq.to_be_bytes());
    mbuf[8] = ty;
    mbuf[9] = 0x03;
    mbuf[10] = 0x03;
    let dl = data.len() as u16;
    mbuf[11] = (dl >> 8) as u8;
    mbuf[12] = dl as u8;
    mbuf[13..13 + data.len()].copy_from_slice(data);
    let mac = crate::dl::hmac(mac_key, &mbuf[..13 + data.len()]);
    if mac != got_mac {
        return -1;
    }
    let take = data.len().min(out.len());
    out[..take].copy_from_slice(&data[..take]);
    take as i32
}

/// 握手失败的原因码：-10 网络 -11 密码套件不支持 -12 证书链不可信 -13 Finished 不对
fn client_hello(host: &str) -> usize {
    let mut b = [0u8; 512];
    let mut n = 4usize; // 握手头占位
    b[n] = 0x03; b[n + 1] = 0x03; n += 2;
    rnd_fill(&mut b[n..n + 32]);
    unsafe { CR.copy_from_slice(&b[n..n + 32]); }
    n += 32;
    b[n] = 0; n += 1;
    b[n] = 0x00; b[n + 1] = 0x06; n += 2;
    b[n] = 0xc0; b[n + 1] = 0x2b; n += 2; // ECDHE_ECDSA_AES128_GCM_SHA256
    b[n] = 0xc0; b[n + 1] = 0x2f; n += 2; // ECDHE_RSA_AES128_GCM_SHA256
    b[n] = 0x00; b[n + 1] = 0xff; n += 2; // secure renegotiation SCSV
    b[n] = 0x01; b[n + 1] = 0x00; n += 2;

    let ext_at = n;
    n += 2;
    // SNI
    if crate::net::parse_ip(host).is_none() {
        let sn = host.as_bytes();
        b[n] = 0x00; b[n + 1] = 0x00; n += 2;
        let elen_at = n; n += 2;
        b[n] = ((sn.len() + 3) >> 8) as u8; b[n + 1] = (sn.len() + 3) as u8; n += 2;
        b[n] = 0x00; n += 1;
        b[n] = (sn.len() >> 8) as u8; b[n + 1] = sn.len() as u8; n += 2;
        b[n..n + sn.len()].copy_from_slice(sn); n += sn.len();
        let el = n - elen_at - 2;
        b[elen_at] = (el >> 8) as u8; b[elen_at + 1] = el as u8;
    }
    // ec_point_formats: uncompressed
    b[n] = 0x00; b[n + 1] = 0x0b; n += 2;
    b[n] = 0x00; b[n + 1] = 0x04; n += 2;
    b[n] = 0x03; n += 1;
    b[n] = 0x00; b[n + 1] = 0x01; b[n + 2] = 0x02; n += 3;
    // supported_groups: secp256r1
    b[n] = 0x00; b[n + 1] = 0x0a; n += 2;
    b[n] = 0x00; b[n + 1] = 0x04; n += 2;
    b[n] = 0x00; b[n + 1] = 0x02; n += 2;
    b[n] = 0x00; b[n + 1] = 0x17; n += 2;
    // encrypt_then_mac (empty)
    b[n] = 0x00; b[n + 1] = 0x16; n += 2;
    b[n] = 0x00; b[n + 1] = 0x00; n += 2;
    // signature_algorithms: ecdsa_secp256r1_sha256 + rsa_pkcs1_sha256
    b[n] = 0x00; b[n + 1] = 0x0d; n += 2;
    b[n] = 0x00; b[n + 1] = 0x06; n += 2;
    b[n] = 0x00; b[n + 1] = 0x04; n += 2;
    b[n] = 0x04; b[n + 1] = 0x03; n += 2; // ecdsa_secp256r1_sha256
    b[n] = 0x04; b[n + 1] = 0x01; n += 2; // rsa_pkcs1_sha256

    let ext = n - ext_at - 2;
    b[ext_at] = (ext >> 8) as u8; b[ext_at + 1] = ext as u8;

    b[0] = 1;
    let hl = n - 4;
    b[1] = (hl >> 16) as u8; b[2] = (hl >> 8) as u8; b[3] = hl as u8;
    let rec = &b[..n];
    crate::print!("[CH] ");
    for x in rec.iter() { crate::print!("{:02x}", *x); }
    crate::print!("\n");
    transcript_add(rec);
    if write_record(22, rec) { n } else { 0 }
}

fn rsa_encrypt_pms(n_der: &[u8], msg: &[u8; 48], out: &mut [u8]) -> bool {
    // PKCS#1 v1.5 type 2：00 02 PS(nonzero) 00 msg
    let k = n_der.len();
    if k < 64 || k > bigint::BYTES || msg.len() + 11 > k {
        return false;
    }
    let mut em = [0u8; bigint::BYTES];
    em[0] = 0x00;
    em[1] = 0x02;
    let ps_len = k - 3 - msg.len();
    for i in 0..ps_len {
        let mut v = rnd();
        while v == 0 {
            v = rnd();
        }
        em[2 + i] = v;
    }
    em[2 + ps_len] = 0x00;
    em[3 + ps_len..3 + ps_len + msg.len()].copy_from_slice(msg);

    let mut base = bigint::ZERO;
    let mut m = bigint::ZERO;
    if !bigint::from_be(&em[..k], &mut base) || !bigint::from_be(n_der, &mut m) {
        return false;
    }
    let c = bigint::modpow_65537(&base, &m);
    let mut cb = [0u8; bigint::BYTES];
    bigint::to_be(&c, &mut cb);
    out[..k].copy_from_slice(&cb[bigint::BYTES - k..]);
    true
}

/// 主入口：拿一页 https。成功时把明文 HTTP 响应写进 net::CLI_BUF，返回 0
pub fn https_get(ip: [u8; 4], port: u16, host: &str, path: &str, timeout_ms: u64) -> i32 {
    https_get_mode(ip, port, host, path, timeout_ms, false)
}

/// `--insecure`：只给本地自签调试用，跳过证书链校验（正式路径永远校验）
pub fn https_get_mode(ip: [u8; 4], port: u16, host: &str, path: &str, timeout_ms: u64, insecure: bool) -> i32 {
    rng_seed();
    unsafe {
        INL = 0; INP = 0; TRN = 0; PLAINN = 0; CSEQ = 0; SSEQ = 0; LEAFN = 0;
    }
    if crate::net::tcp_open(ip, port, timeout_ms) != 0 {
        return -10;
    }
    if client_hello(host) == 0 {
        crate::net::tcp_close();
        return -10;
    }

    let mut leaf_cn = [0u8; 64];
    let mut cn_len = 0usize;
    let mut cipher: u16 = 0;
    let mut got_cert = false;
    let mut done = false;

    while !done {
        let (ty, len) = match read_record(timeout_ms) {
            Some(v) => v,
            None => return -10,
        };
        let payload = take(len);
        match ty {
            22 => {
                // 一个记录里可能塞多条握手消息
                let mut off = 0usize;
                while off + 4 <= payload.len() {
                    let hty = payload[off];
                    let hl = u32::from_be_bytes([0, payload[off + 1], payload[off + 2], payload[off + 3]]) as usize;
                    if off + 4 + hl > payload.len() {
                        break;
                    }
                    let body = &payload[off + 4..off + 4 + hl];
                    match hty {
                        2 => {
                            // ServerHello: ver(2) random(32) sid  cipher(2) comp(1) [ext]
                            if body.len() < 38 {
                                return -10;
                            }
                            set_srand(&body[2..34]);
                            if DBG {
                                crate::print!("[SR] ");
                                for b in body[2..34].iter() { crate::print!("{:02x}", *b); }
                                crate::print!("\n");
                            }
                            let sid = body[34] as usize;
                            let cpos = 35 + sid;
                            if cpos + 2 > body.len() {
                                return -10;
                            }
                            cipher = u16::from_be_bytes([body[cpos], body[cpos + 1]]);
                            if cipher != 0x003c && cipher != 0xc02f && cipher != 0xc02b {
                                crate::print!("[TLS] 服务端套件 {:04x}\n", cipher);
                                crate::net::tcp_close();
                                return -11;
                            }
                            unsafe {
                                SUITE = cipher;
                                IS_GCM = (cipher & 0xff00) == 0xc000;
                                IS_ECDSA = cipher == 0xc02b;
                            }
                            // 扫 ServerHello 扩展，看有没有 extended_master_secret (0x0017)
                            let mut ep = cpos + 3;
                            if ep + 2 <= body.len() {
                                let elen = u16::from_be_bytes([body[ep], body[ep + 1]]) as usize;
                                ep += 2;
                                let end = (ep + elen).min(body.len());
                                while ep + 4 <= end {
                                    let et = u16::from_be_bytes([body[ep], body[ep + 1]]);
                                    let l = u16::from_be_bytes([body[ep + 2], body[ep + 3]]) as usize;
                                    ep += 4;
                                    if et == 0x0017 { unsafe { EMS = true; } }
                                    ep += l;
                                }
                            }
                        }
                        11 => {
                            // Certificate: 3 字节总长，然后逐张 3 字节长
                            if body.len() < 3 {
                                return -10;
                            }
                            let total = u32::from_be_bytes([0, body[0], body[1], body[2]]) as usize;
                            let mut p = 3usize;
                            let mut idx = 0;
                            unsafe { LEAFN = 0; NCHAIN = 0; }
                            while p + 3 <= body.len() && p < total + 3 {
                                let cl = u32::from_be_bytes([0, body[p], body[p + 1], body[p + 2]]) as usize;
                                p += 3;
                                if p + cl > body.len() {
                                    break;
                                }
                                if idx == 0 {
                                    unsafe {
                                        LEAF[..cl].copy_from_slice(&body[p..p + cl]);
                                        LEAFN = cl;
                                    }
                                    got_cert = true;
                                }
                                if idx < 4 && cl <= 4096 {
                                    unsafe {
                                        CHAIN[idx][..cl].copy_from_slice(&body[p..p + cl]);
                                        CHAINLEN[idx] = cl;
                                        NCHAIN = idx + 1;
                                    }
                                }
                                idx += 1;
                                p += cl;
                            }
                        }
                        14 => done = true,
                        12 => {
                            // ServerKeyExchange（仅 ECDHE）：curve/named/point + sig
                            if !unsafe { IS_GCM } {
                                return -11;
                            }
                            if body.len() < 4 + 65 {
                                return -11;
                            }
                            if body[0] != 3 || body[1] != 0x00 || body[2] != 0x17 || body[3] != 65 {
                                return -11;
                            }
                            let p = &body[4..69];
                            if p[0] != 0x04 {
                                return -11;
                            }
                            unsafe {
                                for i in 0..32 { CLI_PUB[i] = p[1 + i]; CLI_PUB[32 + i] = p[33 + i]; }
                            }
                            let rest = &body[69..];
                            if rest.len() < 4 {
                                return -11;
                            }
                            let alg = u16::from_be_bytes([rest[0], rest[1]]);
                            let sl = u16::from_be_bytes([rest[2], rest[3]]) as usize;
                            let want = if unsafe { IS_ECDSA } { 0x0403u16 } else { 0x0401u16 };
                            if alg != want || 4 + sl > rest.len() || sl > 512 {
                                return -11;
                            }
                            unsafe {
                                SKE_PARAMS[..69].copy_from_slice(&body[..69]);
                                SKE_PARAMSN = 69;
                                SKE_SIG[..sl].copy_from_slice(&rest[4..4 + sl]);
                                SKE_SIGN = sl;
                            }
                        }
                        _ => {}
                    }
                    transcript_add(&payload[off..off + 4 + hl]);
                    off += 4 + hl;
                }
            }
            21 => {
                crate::print!("[TLS] 服务端告警 level={} desc={}\n", payload[0], payload[1]);
                crate::net::tcp_close();
                return -11;
            }
            _ => {}
        }
    }

    if !got_cert || (cipher != 0x003c && cipher != 0xc02f && cipher != 0xc02b) {
        crate::print!("[TLS] 没拿到证书或套件不配 cert={} cipher={:04x}\n", got_cert as u8, cipher);
        crate::net::tcp_close();
        return -11;
    }

    // 验链：内置公共根库 + 内嵌测试根，逐级验签（RSA-SHA256 / ECDSA-SHA256）
    let mut rsa_key: Option<(&[u8], u32)> = None;
    {
        let leaf_der = unsafe { &LEAF[..LEAFN] };
        let leaf = match crate::x509::parse(leaf_der) {
            Some(c) => c,
            None => {
                crate::net::tcp_close();
                return -12;
            }
        };
        cn_len = crate::x509::common_name(leaf.subject, &mut leaf_cn);
        if !insecure {
            let mut chain_buf: [&[u8]; 8] = [&[]; 8];
            let n = unsafe { NCHAIN }.min(8);
            for i in 0..n {
                chain_buf[i] = crt(i);
            }
            // 链：服务端给的证书 + 构建机系统信任库（kernel/src/roots.bin）
            let code = tls_chain::verify_system(&chain_buf[..n], host);
            if code != 0 {
                crate::print!("[TLS] 证书链校验失败 code={}\n", code);
                crate::net::tcp_close();
                return -12;
            }
            crate::print!("[TLS] 证书链校验通过（{} 张证书）\n", n);
        }
        if let Some(p) = crate::x509::ec_pub(leaf.spki) {
            unsafe {
                LEAF_EC[..32].copy_from_slice(&p.0);
                LEAF_EC[32..].copy_from_slice(&p.1);
            }
        }
        rsa_key = crate::x509::rsa_pub(leaf.spki);
    }

    // 预主密钥：GCM 走 ECDHE，否则沿用 RSA 加密的 48 字节
    let mut pms = [0u8; 48];
    pms[0] = 0x03;
    pms[1] = 0x03;
    for i in 2..48 {
        pms[i] = rnd();
    }
    let mut cke = [0u8; 96];
    let cke_len;
    if unsafe { IS_GCM } {
        // 验 SKE 签名：CR || SRAND || curve+point
        let mut sb = [0u8; 32 + 32 + 160];
        unsafe {
            sb[..32].copy_from_slice(&CR);
            sb[32..64].copy_from_slice(&SRAND);
            sb[64..64 + SKE_PARAMSN].copy_from_slice(&SKE_PARAMS[..SKE_PARAMSN]);
        }
        let h = crate::dl::sha256(&sb[..64 + unsafe { SKE_PARAMSN }]);
        let sig_ok = if unsafe { IS_ECDSA } {
            match crate::x509::ecdsa_sig_parts(unsafe { &SKE_SIG[..SKE_SIGN] }) {
                Some((r, s2)) => {
                    let mut qx = [0u8; 32];
                    let mut qy = [0u8; 32];
                    unsafe {
                        qx.copy_from_slice(&LEAF_EC[..32]);
                        qy.copy_from_slice(&LEAF_EC[32..]);
                    }
                    crate::p256::ecdsa_verify(&qx, &qy, &h, &r, &s2)
                }
                None => false,
            }
        } else {
            match rsa_key {
                Some((n_der, _)) => crate::tls::rsa_verify(n_der, unsafe { &SKE_SIG[..SKE_SIGN] }, &h),
                None => false,
            }
        };
        if !sig_ok {
            crate::print!("[TLS] ServerKeyExchange 签名不对\n");
            crate::net::tcp_close();
            return -13;
        }
        // 客户端临时私钥 + 公钥
        let mut d = [0u8; 32];
        for i in 0..32 { d[i] = rnd(); }
        d[0] &= 0x7f;
        let mut px = [0u8; 32];
        let mut py = [0u8; 32];
        crate::p256::keypair(&d, &mut px, &mut py);
        unsafe {
            CLI_PRIV = d;
            let _ = (px, py);
        }
        let peer = unsafe { CLI_PUB };
        let mut pax = [0u8; 32];
        let mut pay = [0u8; 32];
        pax.copy_from_slice(&peer[..32]);
        pay.copy_from_slice(&peer[32..]);
        let mut shared = [0u8; 32];
        if !crate::p256::on_curve(&pax, &pay) || !crate::p256::shared(&d, &pax, &pay, &mut shared) {
            crate::net::tcp_close();
            return -12;
        }
        pms[..32].copy_from_slice(&shared);
        cke[0] = 65;      // ECPoint 长度（1 字节）
        cke[1] = 0x04;
        cke[2..34].copy_from_slice(&px);
        cke[34..66].copy_from_slice(&py);
        cke_len = 66;
    } else {
    unsafe {
        if DBG {
            crate::print!("[PMS] ");
            for b in pms.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
        }
    }
    let n_der = match rsa_key {
        Some((n, _)) => n,
        None => {
            crate::net::tcp_close();
            return -12;
        }
    };
    let mut enc = [0u8; bigint::BYTES];
    if !rsa_encrypt_pms(n_der, &pms, &mut enc) {
        crate::net::tcp_close();
        return -12;
    }
    let k = n_der.len();
    unsafe {
        if DBG {
            crate::print!("[CT] ");
            for b in enc[bigint::BYTES - k..].iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
        }
    }
    cke[..2].copy_from_slice(&[0x00, k as u8]);
    cke[2..2 + k].copy_from_slice(&enc[..k]);
    cke_len = 2 + k;
    }
    let body_len = cke_len;
    let mut hs = [0u8; 320];
    hs[0] = 0x10;
    hs[1] = ((body_len >> 16) & 0xff) as u8;
    hs[2] = ((body_len >> 8) & 0xff) as u8;
    hs[3] = (body_len & 0xff) as u8;
    hs[4..4 + cke_len].copy_from_slice(&cke[..cke_len]);
    let hs = &hs[..4 + body_len];

    transcript_add(hs);
    if !write_record(22, hs) {
        crate::net::tcp_close();
        return -10;
    }

    // 主密钥与密钥块
    let mut seed = [0u8; 64];
    unsafe {
        seed[..32].copy_from_slice(&CR);
        seed[32..].copy_from_slice(&SRAND);
    }
    let mut master = [0u8; 48];
    let pms_len = if unsafe { IS_GCM } { 32 } else { 48 };
    if unsafe { EMS } {
        let sh = transcript_hash();
        prf(&pms[..pms_len], b"extended master secret", &sh, &mut master);
    } else {
        prf(&pms[..pms_len], b"master secret", &seed, &mut master);
    }
    let mut kb = [0u8; 96];
    let mut seed2 = [0u8; 64];
    seed2[..32].copy_from_slice(&seed[32..]);
    seed2[32..].copy_from_slice(&seed[..32]);
    prf(&master, b"key expansion", &seed2, &mut kb);
    unsafe {
        if IS_GCM {
            CKEY.copy_from_slice(&kb[0..16]);
            SKEY.copy_from_slice(&kb[16..32]);
            CSALT.copy_from_slice(&kb[32..36]);
            SSALT.copy_from_slice(&kb[36..40]);
        } else {
            CMAC.copy_from_slice(&kb[0..32]);
            SMAC.copy_from_slice(&kb[32..64]);
            CKEY.copy_from_slice(&kb[64..80]);
            SKEY.copy_from_slice(&kb[80..96]);
        }
        MASTER = master;
    }

    unsafe {
        if DBG {
            crate::print!("[KEYLOG] CR ");
            for b in CR.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n[KEYLOG] MS ");
            for b in master.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
        }
    }

    // 客户端 Finished：PRF(master, "client finished", 抄本哈希)
    let th = transcript_hash();
    let mut cf = [0u8; 12];
    prf(&master, b"client finished", &th, &mut cf);
    let mut fin = [0u8; 16];
    fin[..4].copy_from_slice(&[0x14, 0x00, 0x00, 0x0c]);
    fin[4..].copy_from_slice(&cf);
    transcript_add(&fin);

    unsafe {
        if DBG {
            crate::print!("[CHK] ");
            for b in kb[64..80].iter() { crate::print!("{:02x}", *b); }
            crate::print!(" vs ");
            for b in CKEY.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
            crate::print!("[KB] ");
            for b in kb.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n[TH] ");
            for b in th.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n[CF] ");
            for b in cf.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
        }
    }
    if !write_record(20, &[0x01]) {
        crate::net::tcp_close();
        return -10;
    }
    unsafe {
        CSEQ = 0;
        if DBG {
            crate::print!("[CK] ");
            for b in CKEY.iter() { crate::print!("{:02x}", *b); }
            crate::print!("\n");
        }
        if record_encrypt(22, &CKEY, &CMAC, CSEQ, &fin) == 0 {
            crate::net::tcp_close();
            return -10;
        }
        CSEQ = 1;
    }

    // 服务端 CCS + Finished
    let mut server_finished_ok = false;
    let mut ccs = false;
    let mut steps = 0;
    while steps < 8 {
        steps += 1;
        let (ty, len) = match read_record(timeout_ms) {
            Some(v) => v,
            None => return -10,
        };
        let payload = take(len);
        if ty == 20 {
            ccs = true;
            continue;
        }
        if ty == 22 && !ccs {
            // CCS 之前的明文握手（NewSessionTicket 等）直接跳过
            continue;
        }
        if ty == 22 {
            let mut out = [0u8; 64];
            let n = record_decrypt(22, &unsafe { SKEY }, &unsafe { SMAC }, unsafe { SSEQ }, payload, &mut out);
            unsafe { SSEQ += 1; }
            if n < 0 {
                return -13;
            }
            let n = n as usize;
            if n >= 16 && out[0] == 0x14 {
                let mut expect = [0u8; 12];
                let th2 = transcript_hash();
                prf(&master, b"server finished", &th2, &mut expect);
                server_finished_ok = out[4..16] == expect;
                break;
            }
        }
    }
    if !server_finished_ok {
        crate::net::tcp_close();
        return -13;
    }

    // 真正的请求：GET path
    let mut req = [0u8; 300];
    let mut n = 0usize;
    let head = b"GET ";
    req[..head.len()].copy_from_slice(head);
    n = head.len();
    for b in path.as_bytes() {
        req[n] = *b;
        n += 1;
    }
    let tail = b" HTTP/1.0\r\nHost: ";
    for b in tail {
        req[n] = *b;
        n += 1;
    }
    for b in host.as_bytes() {
        req[n] = *b;
        n += 1;
    }
    for b in b"\r\nUser-Agent: aster/0.9\r\nConnection: close\r\n\r\n" {
        req[n] = *b;
        n += 1;
    }
    unsafe {
        if record_encrypt(23, &CKEY, &CMAC, CSEQ, &req[..n]) == 0 {
            crate::net::tcp_close();
            return -10;
        }
        CSEQ += 1;
        PLAINN = 0;
    }

    // 收响应：可能是多条记录，直到对端关连接或超时
    let mut idle = 0;
    while idle < 40 {
        let (ty, len) = match read_record(timeout_ms) {
            Some(v) => v,
            None => break,
        };
        let payload = take(len);
        match ty {
            23 => {
                let out = unsafe { &mut *core::ptr::addr_of_mut!(RECOUT) };
                let r = record_decrypt(23, &unsafe { SKEY }, &unsafe { SMAC }, unsafe { SSEQ }, payload, out);
                unsafe { SSEQ += 1; }
                if r < 0 {
                    break;
                }
                let r = r as usize;
                unsafe {
                    let room = PLAIN.len() - PLAINN;
                    let t = r.min(room).min(out.len());
                    PLAIN[PLAINN..PLAINN + t].copy_from_slice(&out[..t]);
                    PLAINN += t;
                }
                idle = 0;
            }
            21 => break,
            _ => {}
        }
        idle += 1;
    }
    crate::net::tcp_close();

    unsafe {
        let n = PLAINN;
        crate::net::cli_store(&PLAIN[..n]);
        // 页面上能看到证书是谁签的
        if cn_len > 0 {
            crate::web::set_tls_note(&leaf_cn[..cn_len]);
        }
    }
    0
}
