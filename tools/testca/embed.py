#!/usr/bin/env python3
"""把 tools/testca 下的证书写进 kernel/src/tls_chain.rs（CA_DER / LEAF_DER 及其元数据）。"""
import base64, re, pathlib, subprocess, sys

root = pathlib.Path(__file__).resolve().parents[2]
tc = root / 'tools/testca'
rs = root / 'kernel/src/tls_chain.rs'

def der(p):
    s = (tc / p).read_text()
    b = base64.b64decode(''.join(s.split('\n')[1:-2]))
    return b

def arr(b, name):
    lines = []
    for i in range(0, len(b), 16):
        chunk = ', '.join('0x%02x' % x for x in b[i:i+16])
        lines.append('    ' + chunk + ',')
    return 'pub const %s: [u8; %d] = [\n%s\n];' % (name, len(b), '\n'.join(lines))

def meta(pem, field):
    out = subprocess.run(['openssl', 'x509', '-in', str(tc / pem), '-noout', field],
                         capture_output=True, text=True).stdout.strip()
    return out.split('=', 1)[1]

def days(pem):
    return int(subprocess.run(['openssl', 'x509', '-in', str(tc / pem), '-noout', '-days'],
                              capture_output=True, text=True).stdout.strip())

def unix(pem, flag):
    from datetime import datetime, timezone
    raw = subprocess.run(['openssl', 'x509', '-in', str(tc / pem), '-noout', flag],
                         capture_output=True, text=True).stdout.strip()
    raw = raw.split('=', 1)[1].replace('  ', ' ')
    t = datetime.strptime(raw, '%b %d %H:%M:%S %Y %Z').replace(tzinfo=timezone.utc)
    return str(int(t.timestamp()))

src = rs.read_text()
src = re.sub(r'pub const CA_DER: \[u8; \d+\] = \[.*?\];', arr(der('ca.pem'), 'CA_DER'), src, flags=re.S)
src = re.sub(r'pub const LEAF_DER: \[u8; \d+\] = \[.*?\];', arr(der('leaf.pem'), 'LEAF_DER'), src, flags=re.S)
src = re.sub(r'pub const LEAF_NOT_BEFORE: i64 = [^;]*;',
             'pub const LEAF_NOT_BEFORE: i64 = %s;' % unix('leaf.pem', '-startdate'), src)
src = re.sub(r'pub const LEAF_NOT_AFTER: i64 = [^;]*;',
             'pub const LEAF_NOT_AFTER: i64 = %s;' % unix('leaf.pem', '-enddate'), src)
rs.write_text(src)
print('已写入 %s：CA %d B，leaf %d B' % (rs, len(der('ca.pem')), len(der('leaf.pem'))))
