//! Aster Kernel — 最小 DER 解析
//!
//! X.509 证书就是一层套一层的 DER：SEQUENCE 里装 INTEGER、OID、UTCTime、
//! BIT STRING。这里只做"读结构"，不做 ASN.1 全语义，够证书链用即可。
#![allow(dead_code)]

#[derive(Clone, Copy)]
pub struct Tlv<'a> {
    pub tag: u8,
    pub body: &'a [u8],
}

pub const TAG_INTEGER: u8 = 0x02;
pub const TAG_BIT_STRING: u8 = 0x03;
pub const TAG_OID: u8 = 0x06;
pub const TAG_UTF8: u8 = 0x0c;
pub const TAG_PRINTABLE: u8 = 0x13;
pub const TAG_T61: u8 = 0x14;
pub const TAG_IA5: u8 = 0x16;
pub const TAG_UTC_TIME: u8 = 0x17;
pub const TAG_GEN_TIME: u8 = 0x18;
pub const TAG_SEQUENCE: u8 = 0x30;
pub const TAG_SET: u8 = 0x31;

/// 多字节 tag（X.509 里常见的是 [0] 0xa0、[3] 0xa3）
pub fn is_context(tag: u8) -> bool { tag & 0xc0 == 0x80 }

/// 读一个 TLV，返回 (元素, 余下字节)
pub fn one<'a>(b: &'a [u8]) -> Option<(Tlv<'a>, &'a [u8])> {
    if b.len() < 2 {
        return None;
    }
    let tag = b[0];
    let first = b[1];
    let (len, hdr) = if first & 0x80 == 0 {
        (first as usize, 2usize)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 || b.len() < 2 + n {
            return None;
        }
        let mut v = 0usize;
        for i in 0..n {
            v = (v << 8) | b[2 + i] as usize;
        }
        (v, 2 + n)
    };
    if b.len() < hdr + len {
        return None;
    }
    Some((Tlv { tag, body: &b[hdr..hdr + len] }, &b[hdr + len..]))
}

pub struct Iter<'a> {
    rest: &'a [u8],
}

impl<'a> Iter<'a> {
    pub fn new(b: &'a [u8]) -> Self { Iter { rest: b } }
    pub fn next(&mut self) -> Option<Tlv<'a>> {
        let (t, rest) = one(self.rest)?;
        self.rest = rest;
        Some(t)
    }
}

/// SEQUENCE/SET 的子元素
pub fn children<'a>(t: &Tlv<'a>) -> Iter<'a> { Iter::new(t.body) }

/// 取第 n 个元素（0 起）
pub fn nth<'a>(b: &'a [u8], n: usize) -> Option<Tlv<'a>> {
    let mut it = Iter::new(b);
    for _ in 0..n {
        it.next()?;
    }
    it.next()
}

/// INTEGER 去掉前导 0（DER 里正数最高位为 1 时会补一个 0x00）
pub fn int_bytes<'a>(t: &Tlv<'a>) -> Option<&'a [u8]> {
    if t.tag != TAG_INTEGER || t.body.is_empty() {
        return None;
    }
    let mut b = t.body;
    while b.len() > 1 && b[0] == 0 {
        b = &b[1..];
    }
    Some(b)
}

/// BIT STRING 去掉"未用位数"那一字节
pub fn bit_bytes<'a>(t: &Tlv<'a>) -> Option<&'a [u8]> {
    if t.tag != TAG_BIT_STRING || t.body.is_empty() {
        return None;
    }
    let unused = t.body[0];
    if unused > 7 || t.body.len() < 1 {
        return None;
    }
    Some(&t.body[1..])
}

pub fn oid_is(t: &Tlv<'_>, oid: &[u8]) -> bool { t.tag == TAG_OID && t.body == oid }

/// 在 Name（RDNSequence）里找一个属性（OID 最后一段 + 字符串），
/// 例如 CN = 2.5.4.3 → oid_tail = &[0x03]
pub fn rdn_attr<'a>(name_body: &'a [u8], oid_tail: &[u8]) -> Option<&'a [u8]> {
    let mut sets = Iter::new(name_body);
    while let Some(set) = sets.next() {
        let mut atv = Iter::new(set.body);
        while let Some(seq) = atv.next() {
            let mut parts = Iter::new(seq.body);
            let oid = parts.next()?;
            let val = parts.next()?;
            if oid.tag == TAG_OID
                && oid.body.len() >= oid_tail.len()
                && &oid.body[oid.body.len() - oid_tail.len()..] == oid_tail
            {
                return Some(val.body);
            }
        }
    }
    None
}

/// UTCTime（YYMMDDHHMMSSZ）或 GeneralizedTime（YYYYMMDDHHMMSSZ）→ Unix 秒
pub fn time_to_unix(t: &Tlv<'_>) -> Option<i64> {
    let b = t.body;
    if b.last() != Some(&b'Z') {
        return None;
    }
    let digits = &b[..b.len() - 1];
    let num = |s: &[u8]| -> Option<i64> {
        let mut v = 0i64;
        for &c in s {
            if !c.is_ascii_digit() { return None; }
            v = v * 10 + (c - b'0') as i64;
        }
        Some(v)
    };
    let (y, rest) = if t.tag == TAG_UTC_TIME {
        if digits.len() != 12 { return None; }
        let yy = num(&digits[0..2])?;
        // RFC 5280：69..99 → 19xx，00..68 → 20xx
        ((if yy >= 69 { 1900 } else { 2000 }) + yy, &digits[2..])
    } else if t.tag == TAG_GEN_TIME {
        if digits.len() != 14 { return None; }
        (num(&digits[0..4])?, &digits[4..])
    } else {
        return None;
    };
    let mo = num(&rest[0..2])?;
    let d = num(&rest[2..4])?;
    let h = num(&rest[4..6])? as i64;
    let mi = num(&rest[6..8])? as i64;
    let s = num(&rest[8..10])? as i64;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + s)
}

/// Howard Hinnant 的 days_from_civil
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn ymd_from_unix(secs: i64) -> (i64, i64, i64) {
    let z = secs / 86_400 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
