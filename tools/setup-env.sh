#!/bin/sh
# 云主机被回收后的一键恢复：apt 源、交叉工具链、QEMU、以及发布/打包要用的宿主工具。
# 用法： sh tools/setup-env.sh   （可重复执行，幂等）
set -e

if [ -f /etc/apt/sources.list.d/nodesource.sources ]; then
  sudo rm -f /etc/apt/sources.list.d/nodesource.sources
fi
if [ -f /etc/apt/sources.list ]; then
  sudo sed -i 's|http://archive.ubuntu.com/ubuntu/|https://mirrors.tuna.tsinghua.edu.cn/ubuntu/|g; s|http://security.ubuntu.com/ubuntu/|https://mirrors.tuna.tsinghua.edu.cn/ubuntu/|g' /etc/apt/sources.list
fi
sudo rm -rf /var/lib/apt/lists/partial
sudo apt-get update

# A 组：编译 + 运行
#   gcc/g++/binutils 交叉工具链、qemu、FAT 工具（SD 卡镜像）
#   openssl/python3 是证书、镜像、网站工具链要用的
# B 组：发布与拉取
#   git/gh 用来推代码和发 Release；curl/xz/zip 用来打包和上传
sudo apt-get install -y \
    gcc-aarch64-linux-gnu g++-aarch64-linux-gnu binutils-aarch64-linux-gnu \
    qemu-system-arm qemu-utils dosfstools mtools \
    genisoimage xorriso zstd pv socat pigz jq parted fdisk ntfs-3g udisks2 \
    openssl python3 python3-pil \
    git curl wget xz-utils zip unzip ca-certificates

# gh 在部分镜像里叫 gh，缺了就退回到官方 apt 源装（装不上不阻塞编译）
if ! command -v gh >/dev/null 2>&1; then
  sudo mkdir -p -m 755 /etc/apt/keyrings
  curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg \
    | sudo tee /etc/apt/keyrings/githubcli-archive-keyring.gpg >/dev/null || true
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main" \
    | sudo tee /etc/apt/sources.list.d/github-cli.list >/dev/null || true
  sudo apt-get update >/dev/null 2>&1 || true
  sudo apt-get install -y gh >/dev/null 2>&1 || echo "[setup] gh 没装上（可选，不影响编译）"
fi

# Rust：只补 aarch64-unknown-none 目标
if command -v rustup >/dev/null 2>&1; then
  rustup target add aarch64-unknown-none >/dev/null 2>&1 || true
fi

echo
sh "$(dirname "$0")/doctor.sh"
