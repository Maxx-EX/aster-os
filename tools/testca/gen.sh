#!/bin/sh
# 生成 Aster 的本地测试 PKI（可复现）。
# 只用于本地/内网联调；私钥随仓库提交，公网绝不可信这张 CA。
set -e
cd "$(dirname "$0")"

if [ ! -f ca.key ]; then
  openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.pem -days 3650 \
    -subj "/CN=Aster Test Root CA" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" >/dev/null 2>&1
fi

cat > leaf.ext <<'EXT'
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=DNS:aster.local,DNS:www.aster.local,IP:10.0.2.2,IP:127.0.0.1
EXT

openssl req -newkey rsa:2048 -nodes -keyout leaf.key -out leaf.csr -subj "/CN=aster.local" >/dev/null 2>&1
openssl x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -CAcreateserial -out leaf.pem -days 3650 \
  -extfile leaf.ext >/dev/null 2>&1
rm -f leaf.csr ca.srl
echo "ok: ca.pem leaf.pem（SAN: aster.local / www.aster.local / 10.0.2.2 / 127.0.0.1）"
