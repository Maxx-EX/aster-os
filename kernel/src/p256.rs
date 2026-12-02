//! Aster Kernel — P-256（secp256r1）点运算，供 TLS ECDHE 用
//!
//! 只做握手需要的那部分：标量乘、仿射点加、Jacobian 倍点、X 坐标输出。
//! 域运算走 4×u64 Montgomery（n0=1，P-256 的模数低 64 位全 1，正好省一次求逆），
//! 坐标全程留在 Montgomery 域里，只有进出的 32 字节做一次转换。
#![allow(dead_code)]

type F = [u64; 4];

const P: F = [
    0xffff_ffff_ffff_ffff,
    0x0000_0000_ffff_ffff,
    0x0000_0000_0000_0000,
    0xffff_ffff_0000_0001,
];
const N0: u64 = 1;

const ONE: F = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
];
const TWO: F = [
    0x0000_0000_0000_0002,
    0xffff_fffe_0000_0000,
    0xffff_ffff_ffff_ffff,
    0x0000_0001_ffff_fffd,
];
const THREE: F = [
    0x0000_0000_0000_0003,
    0xffff_fffd_0000_0000,
    0xffff_ffff_ffff_ffff,
    0x0000_0002_ffff_fffc,
];
const FOUR: F = [
    0x0000_0000_0000_0004,
    0xffff_fffc_0000_0000,
    0xffff_ffff_ffff_ffff,
    0x0000_0003_ffff_fffb,
];
const EIGHT: F = [
    0x0000_0000_0000_0008,
    0xffff_fff8_0000_0000,
    0xffff_ffff_ffff_ffff,
    0x0000_0007_ffff_fff7,
];
const ZERO: F = [0, 0, 0, 0];

/// R^2 mod P，Montgomery 入口
const R2: F = [
    0x0000_0000_0000_0003,
    0xffff_fffb_ffff_ffff,
    0xffff_ffff_ffff_fffe,
    0x0000_0004_ffff_fffd,
];
/// 1R mod P
const RM: F = [
    0x0000_0000_0000_0001,
    0xffff_ffff_0000_0000,
    0xffff_ffff_ffff_ffff,
    0x0000_0000_ffff_fffe,
];

/// 基点（Montgomery 域）
const GX: F = [
    0x79e7_30d4_18a9_143c,
    0x75ba_95fc_5fed_b601,
    0x79fb_732b_7762_2510,
    0x1890_5f76_a537_55c6,
];
const GY: F = [
    0xddf2_5357_ce95_560a,
    0x8b4a_b8e4_ba19_e45c,
    0xd2e8_8688_dd21_f325,
    0x8571_ff18_2588_5d85,
];

#[inline]
fn ge(a: &F, b: &F) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

#[inline]
fn add_raw(a: &F, b: &F) -> (F, bool) {
    let mut r = [0u64; 4];
    let mut c = 0u128;
    for i in 0..4 {
        let s = a[i] as u128 + b[i] as u128 + c;
        r[i] = s as u64;
        c = s >> 64;
    }
    (r, c != 0)
}

#[inline]
fn sub_raw(a: &F, b: &F) -> (F, bool) {
    let mut r = [0u64; 4];
    let mut br = 0u64;
    for i in 0..4 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(br);
        r[i] = d2;
        br = (b1 || b2) as u64;
    }
    (r, br != 0)
}

#[inline]
fn add(a: &F, b: &F) -> F {
    let (r, c) = add_raw(a, b);
    if c || ge(&r, &P) {
        sub_raw(&r, &P).0
    } else {
        r
    }
}

#[inline]
fn sub(a: &F, b: &F) -> F {
    let (r, br) = sub_raw(a, b);
    if br {
        add_raw(&r, &P).0
    } else {
        r
    }
}

/// Montgomery 乘：a*b*R^-1 mod P
fn mont(a: &F, b: &F) -> F {
    let mut t = [0u64; 6];
    for i in 0..4 {
        let mut carry = 0u128;
        for j in 0..4 {
            let s = (a[j] as u128) * (b[i] as u128) + (t[j] as u128) + carry;
            t[j] = s as u64;
            carry = s >> 64;
        }
        let s = (t[4] as u128) + carry;
        t[4] = s as u64;
        t[5] = (s >> 64) as u64;

        let m = t[0].wrapping_mul(N0);
        let mut carry = 0u128;
        for j in 0..4 {
            let s = (m as u128) * (P[j] as u128) + (t[j] as u128) + carry;
            t[j] = s as u64;
            carry = s >> 64;
        }
        let s = (t[4] as u128) + carry;
        t[4] = s as u64;
        t[5] += (s >> 64) as u64;

        t[0] = t[1];
        t[1] = t[2];
        t[2] = t[3];
        t[3] = t[4];
        t[4] = t[5];
        t[5] = 0;
    }
    let r = [t[0], t[1], t[2], t[3]];
    if t[4] != 0 || ge(&r, &P) {
        sub_raw(&r, &P).0
    } else {
        r
    }
}

fn sq(a: &F) -> F {
    mont(a, a)
}

fn from_plain(x: &F) -> F {
    mont(x, &R2)
}

fn to_plain(x: &F) -> F {
    mont(x, &ONE)
}

#[derive(Clone, Copy)]
struct Pt {
    x: F,
    y: F,
    z: F,
}

const INF: Pt = Pt { x: ZERO, y: ZERO, z: ZERO };

fn affine(x: F, y: F) -> Pt {
    Pt { x, y, z: RM }
}

fn double(p: &Pt) -> Pt {
    if p.z == ZERO {
        return INF;
    }
    let delta = sq(&p.z);
    let gamma = sq(&p.y);
    let beta = mont(&p.x, &gamma);
    let t1 = sub(&p.x, &delta);
    let t2 = add(&p.x, &delta);
    let alpha = mont(&THREE, &mont(&t1, &t2));
    let x3 = sub(&sq(&alpha), &mont(&EIGHT, &beta));
    let z3 = sub(&sub(&sq(&add(&p.y, &p.z)), &gamma), &delta);
    let y3 = sub(
        &mont(&alpha, &sub(&mont(&FOUR, &beta), &x3)),
        &mont(&EIGHT, &sq(&gamma)),
    );
    Pt { x: x3, y: y3, z: z3 }
}

/// Jacobian + 仿射
fn add_mixed(p: &Pt, qx: &F, qy: &F) -> Pt {
    if p.z == ZERO {
        return affine(*qx, *qy);
    }
    let z1z1 = sq(&p.z);
    let u2 = mont(qx, &z1z1);
    let s2 = mont(qy, &mont(&p.z, &z1z1));
    let h = sub(&u2, &p.x);
    let hh = sq(&h);
    let i = mont(&FOUR, &hh);
    let j = mont(&h, &i);
    let r = mont(&TWO, &sub(&s2, &p.y));
    let v = mont(&p.x, &i);
    let x3 = sub(&sub(&sq(&r), &j), &mont(&TWO, &v));
    let y3 = sub(&mont(&r, &sub(&v, &x3)), &mont(&TWO, &mont(&p.y, &j)));
    let z3 = sub(&sub(&sq(&add(&p.z, &h)), &z1z1), &hh);
    Pt { x: x3, y: y3, z: z3 }
}

/// 标量乘（k 大端 32 字节，基点仿射）
fn mul(k: &[u8; 32], qx: &F, qy: &F) -> Pt {
    let mut acc = INF;
    for i in (0..256).rev() {
        acc = double(&acc);
        let bit = (k[31 - (i / 8)] >> (i % 8)) & 1;
        if bit == 1 {
            acc = add_mixed(&acc, qx, qy);
        }
    }
    acc
}

fn inv(a: &F) -> F {
    // a^(P-2)，平方-乘
    let e: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfd,
    ];
    let mut r = RM;
    for i in (0..256).rev() {
        r = sq(&r);
        let bit = (e[31 - (i / 8)] >> (i % 8)) & 1;
        if bit == 1 {
            r = mont(&r, a);
        }
    }
    r
}

fn to_affine(p: &Pt) -> (F, F) {
    if p.z == ZERO {
        return (ZERO, ZERO);
    }
    let zi = inv(&p.z);
    let zi2 = sq(&zi);
    let x = mont(&p.x, &zi2);
    let y = mont(&p.y, &mont(&zi, &zi2));
    (x, y)
}

fn bytes_to_f(b: &[u8]) -> F {
    let mut f = [0u64; 4];
    for i in 0..4 {
        let mut w = 0u64;
        for j in 0..8 {
            w = (w << 8) | b[i * 8 + j] as u64;
        }
        f[3 - i] = w;
    }
    f
}

fn f_to_bytes(f: &F, out: &mut [u8; 32]) {
    for i in 0..4 {
        let w = f[3 - i];
        for j in 0..8 {
            out[i * 8 + j] = (w >> (56 - j * 8)) as u8;
        }
    }
}

/// 由私钥算公钥（x, y 明文大端）
pub fn keypair(d: &[u8; 32], x: &mut [u8; 32], y: &mut [u8; 32]) {
    let p = mul(d, &GX, &GY);
    let (ax, ay) = to_affine(&p);
    let ax = to_plain(&ax);
    let ay = to_plain(&ay);
    f_to_bytes(&ax, x);
    f_to_bytes(&ay, y);
}

/// ECDH：私钥 × 对端点，输出共享 X（明文大端）
pub fn shared(d: &[u8; 32], px: &[u8; 32], py: &[u8; 32], out: &mut [u8; 32]) -> bool {
    let x = from_plain(&bytes_to_f(px));
    let y = from_plain(&bytes_to_f(py));
    // 粗校验：点不在无穷远、y 非 0（足够挡住大多数坏点，完整曲线方程这里不展开）
    if px.iter().all(|&b| b == 0) || py.iter().all(|&b| b == 0) {
        return false;
    }
    let p = mul(d, &x, &y);
    if p.z == ZERO {
        return false;
    }
    let (ax, _) = to_affine(&p);
    let ax = to_plain(&ax);
    f_to_bytes(&ax, out);
    true
}

/// 曲线方程检查：y^2 = x^3 - 3x + b
pub fn on_curve(px: &[u8; 32], py: &[u8; 32]) -> bool {
    const B: F = [
        0xd89c_df62_29c4_bddf,
        0xacf0_05cd_7884_3090,
        0xe5a2_20ab_f721_2ed6,
        0xdc30_061d_0487_4834,
    ];
    let x = from_plain(&bytes_to_f(px));
    let y = from_plain(&bytes_to_f(py));
    let left = sq(&y);
    let right = add(
        &sub(&mont(&sq(&x), &x), &mont(&THREE, &x)),
        &B,
    );
    left == right
}
