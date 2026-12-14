#!/usr/bin/env python3
"""由 icons/icon.ico 生成 macOS / Linux 打包需要的图标文件。

Tauri 打包要求：Windows 用 icon.ico，macOS 用 icon.icns，
Linux 用 32x32.png / 128x128.png / 128x128@2x.png。
ico 里最大的一帧是 256x256，icns 只放不超过 256 的尺寸（更大的由系统放大，避免插值发虚）。

用法：python tools/gen_icons.py
"""
import os
import struct

from PIL import Image

APP = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "app", "app")
ICONS = os.path.join(APP, "icons")
ICO = os.path.join(ICONS, "icon.ico")


def largest_png_frame(path):
    """取出 ico 里面积最大的 PNG 帧，返回 (bytes, width, height)。"""
    data = open(path, "rb").read()
    _, typ, count = struct.unpack_from("<HHH", data, 0)
    assert typ == 1, "不是 ico 文件"
    best = None
    for i in range(count):
        w, h, _, _, _, _, size, off = struct.unpack_from("<BBBBHHII", data, 6 + 16 * i)
        frame = data[off:off + size]
        if frame[:8] != b"\x89PNG\r\n\x1a\n":
            continue  # BMP 编码的帧跳过（本图标各帧均为 PNG）
        w, h = w or 256, h or 256
        if best is None or w * h > best[1] * best[2]:
            best = (frame, w, h)
    assert best, "ico 里没有 PNG 帧"
    return best


def png_bytes(img):
    import io
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def build_icns(source):
    """icns = 'icns' 头 + 若干 [类型 4B][长度 4B][PNG 数据] 条目。"""
    entries = [
        (b"ic12", 32),    # 32x32
        (b"ic11", 64),    # 32x32 @2x
        (b"ic07", 128),   # 128x128
        (b"ic13", 256),   # 128x128 @2x
        (b"ic08", 256),   # 256x256
    ]
    body = b""
    cache = {}
    for kind, size in entries:
        if size not in cache:
            cache[size] = png_bytes(source.resize((size, size), Image.LANCZOS))
        payload = cache[size]
        body += kind + struct.pack(">I", 8 + len(payload)) + payload
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main():
    frame, w, h = largest_png_frame(ICO)
    assert w == h, "图标不是正方形"
    source = Image.open(__import__("io").BytesIO(frame)).convert("RGBA")
    print(f"源帧 {w}x{h}")

    for name, size in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256)]:
        out = os.path.join(ICONS, name)
        source.resize((size, size), Image.LANCZOS).save(out, format="PNG")
        print("写入", os.path.relpath(out, APP), os.path.getsize(out), "字节")

    out = os.path.join(ICONS, "icon.icns")
    with open(out, "wb") as f:
        f.write(build_icns(source))
    check = Image.open(out)
    print("写入", os.path.relpath(out, APP), os.path.getsize(out), "字节，可读回尺寸", check.size)


if __name__ == "__main__":
    main()
