#!/usr/bin/env python3
"""起 QEMU（ramfb + 键鼠），串口执行若干命令后 screendump 一张 PPM。
用法： python3 tools/qemu-shot.py "cmd1" "cmd2" out.ppm   （@hex:0c0c 注入控制字节）"""
import socket, subprocess, time, sys, os
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MON = '/tmp/aster-shot-mon.sock'
try: os.unlink(MON)
except FileNotFoundError: pass
qemu = ['qemu-system-aarch64', '-M', 'virt', '-cpu', 'cortex-a72', '-m', '512M',
 '-global', 'virtio-mmio.force-legacy=false',
 '-device', 'virtio-net-device,netdev=n0', '-netdev', 'user,id=n0',
 '-device', 'virtio-gpu-device', '-device', 'virtio-keyboard-device', '-device', 'virtio-tablet-device',
 '-device', 'virtio-blk-device,drive=d0',
 '-drive', 'if=none,file=build/aster.img,format=raw,id=d0,file.locking=off,cache=writethrough',
 '-display', 'none', '-serial', 'tcp:127.0.0.1:4477,server,nowait',
 '-monitor', 'unix:%s,server,nowait' % MON, '-kernel', 'build/aster-boot.elf']
p = subprocess.Popen(qemu, cwd=ROOT, stdout=open('/tmp/aster-shot-qemu.log', 'wb'), stderr=subprocess.STDOUT)
time.sleep(9)
s = socket.create_connection(('127.0.0.1', 4477), timeout=8); s.settimeout(2)
def drain(t=2):
    end = time.time() + t
    while time.time() < end:
        try: print(s.recv(65536).decode('utf-8', 'replace'), end='')
        except socket.timeout: pass
drain(2)
for cmd in sys.argv[1:-1]:
    if cmd.startswith('@hex:'):
        for ch in bytes.fromhex(cmd[5:]):
            s.sendall(bytes([ch])); time.sleep(0.05)
        drain(2); continue
    for ch in cmd + '\r':
        s.sendall(ch.encode()); time.sleep(0.02)
    drain(3)
out = sys.argv[-1]
m = socket.socket(socket.AF_UNIX); m.connect(MON); m.settimeout(3)
try: m.recv(4096)
except socket.timeout: pass
time.sleep(1); m.sendall(b'screendump ' + out.encode() + b'\n'); time.sleep(2)
try: m.recv(4096)
except socket.timeout: pass
p.kill()
print('\nshot:', out, os.path.getsize(out))
