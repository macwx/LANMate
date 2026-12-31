#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""LANMate 无头回归 · macOS / Linux 版（不需要鼠标键盘，不依赖 Windows 的系统自动化接口）。

与 test_headless_regression.ps1 / test_interactive_headless.ps1 对应：同一套页面内执行器、同一个探针、
同样的断言。区别只在「怎么读结果」——Windows 靠 UIA 读窗口文字，这里让页面把轨迹和页面文字
写进文件（应用带 --e2e-trace-file=<路径> 启动），脚本读这个文件。

隔离运行：独立的端口（主流程 45110-45115，互动 44110-44115）、配置目录、接收目录，不碰用户真实的数据。

用法（在仓库根目录；先编译好应用和探针，见 --help）：
    python3 tools/e2e_run.py main          # 主流程回归（发现 / 聊天 / 表情 / 文件站 / 下载 / 分发 / 设置 …）
    python3 tools/e2e_run.py interactive   # 互动功能回归（抖一抖 / 聊天室 / 投票 / 找电脑 / 大屏 / 画板 …）
    python3 tools/e2e_run.py all

注意：测试窗口必须真的显示在屏幕上（不锁屏、不被别的窗口完全盖住），否则系统会挂起页面脚本，
执行器就走不动了。带 --e2e- 参数启动时应用会自动把窗口置顶。主流程会在设置页停一下并截一张图
（tools/e2e_mac/settings.png，只截应用窗口）。
"""
import argparse
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import time
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / "tools" / "e2e_mac"
PAGE_MARK = "<<<PAGE>>>"
IS_WIN = sys.platform.startswith("win")

PASS, FAIL = [], []


def check(name, cond, detail=""):
    (PASS if cond else FAIL).append(name)
    print(f"[{'PASS' if cond else 'FAIL'}] {name}" + (f"   <- {detail}" if detail and not cond else ""), flush=True)
    return cond


# ---------- 读结果 ----------

class Page:
    """应用页面的镜像：轨迹行 + 最近一次写入的页面文字。"""

    def __init__(self, path):
        self.path = Path(path)
        if self.path.exists():
            self.path.unlink()

    def read(self):
        try:
            txt = self.path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            return [], ""
        trace, _, page = txt.partition(PAGE_MARK)
        return [l for l in trace.split("\n") if l.startswith("E2E:")], page

    def text(self):
        return "\n".join(self.read()[0]) + "\n" + self.read()[1]

    def wait_trace(self, pattern, secs):
        return self.wait(pattern, secs)

    def wait(self, pattern, secs):
        end = time.time() + secs
        while time.time() < end:
            if re.search(pattern, self.text(), re.M):
                return True
            time.sleep(0.5)
        return False

    def assert_at(self, trace, pattern, name, why=""):
        """等执行器走到某个里程碑，再看页面文字（轨迹和页面文字是一起写下来的，没有时间差）。"""
        if not self.wait("E2E:" + trace, 120):
            check(name, False, f"执行器没有走到 {trace} {why}")
            return False
        return check(name, self.wait(pattern, 15), f"在 {trace} 处页面没有出现 /{pattern}/")


def log_text(paths):
    """探针日志：文件里有一份，标准输出里也有一份（日志目录还没建好时早期几行只在标准输出里）。"""
    if isinstance(paths, (str, Path)):
        paths = [paths]
    out = []
    for p in paths:
        try:
            out.append(Path(p).read_text(encoding="utf-8", errors="replace"))
        except OSError:
            pass
    return "\n".join(out)


def poll_log(path, pattern, tries, step=2.0):
    for _ in range(tries):
        if re.search(pattern, log_text(path), re.M):
            return True
        time.sleep(step)
    return False


# ---------- 进程 ----------

class Proc:
    def __init__(self):
        self.app = None
        self.probe = None

    def stop_all(self):
        for p in (self.probe, self.app):
            if p and p.poll() is None:
                p.terminate()
                try:
                    p.wait(5)
                except subprocess.TimeoutExpired:
                    p.kill()
        self.app = self.probe = None
        time.sleep(1.5)


def spawn(cmd, env, out):
    """启动进程，标准输出写到 out（追加：同一个进程重启时接着写）。"""
    f = open(out, "ab")
    if IS_WIN:
        f.close()
        return subprocess.Popen(cmd, env=env, creationflags=subprocess.CREATE_NO_WINDOW)
    return subprocess.Popen(cmd, env=env, stdout=f, stderr=f, stdin=subprocess.DEVNULL)


def kill_leftovers(app_bin, probe_bin):
    """上一轮没退干净的测试进程会占着端口（中止过的测试常见）：开跑前先清掉，只动这两个程序自己的进程。"""
    if IS_WIN:
        subprocess.run(["taskkill", "/F", "/IM", Path(app_bin).name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(["taskkill", "/F", "/IM", Path(probe_bin).name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return
    out = subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True).stdout
    for line in out.splitlines():
        pid, _, cmd = line.strip().partition(" ")
        if str(app_bin) in cmd or str(probe_bin) in cmd:
            try:
                subprocess.run(["kill", pid], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except OSError:
                pass
    time.sleep(1.5)


def shot_window(path):
    """只截应用窗口（macOS；不拍整个屏幕，免得把用户别的窗口拍进去）。"""
    if not sys.platform.startswith("darwin"):
        return
    try:
        tool = WORK / "winid"
        if not tool.is_file():
            r = subprocess.run(["swiftc", "-O", str(ROOT / "tools" / "winid.swift"), "-o", str(tool)],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
            if r.returncode != 0:
                return
        ids = subprocess.run([str(tool), "lanmate-app"], capture_output=True, text=True, timeout=20).stdout.split()
        if ids:
            subprocess.run(["screencapture", "-x", "-o", "-l", ids[0], str(path)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20)
    except (OSError, subprocess.SubprocessError):
        pass


def find_binaries():
    out = os.environ.get("LANMATE_TARGET_DIR", str(ROOT / "app" / "target" / "debug"))
    exe = ".exe" if IS_WIN else ""
    app = Path(out) / f"lanmate-app{exe}"
    probe = Path(out) / "examples" / f"probe_node{exe}"
    missing = [str(p) for p in (app, probe) if not p.is_file()]
    if missing:
        sys.exit("找不到程序，先编译：\n  cargo build -p lanmate-app\n  cargo build -p lanmate-core --example probe_node\n缺：" + "；".join(missing))
    return app, probe


# ---------- 主流程回归 ----------

def run_main(app_bin, probe_bin):
    print("===== LANMate 无头回归（主流程） =====", flush=True)
    WORK.mkdir(parents=True, exist_ok=True)
    cfg_dir, recv_dir, probe_root = WORK / "reg_config", WORK / "reg_recv", WORK / "reg_root"
    for d in (cfg_dir, recv_dir, probe_root / "tools" / "probe_recv"):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
    (cfg_dir / "config.json").write_text(json.dumps({"nickname": "E2E-Tester", "recv_dir": str(recv_dir)}), encoding="utf-8")
    plog = [probe_root / "tools" / "probe.log", WORK / "reg_probe.out"]

    drop = WORK / "e2e_drop_file.txt"
    drop.write_text(("lanmate-e2e-drop-payload-" + "y" * 200 + "\n") * 4000, encoding="utf-8")
    dispatch = WORK / "e2e_dispatch_test.txt"
    dispatch.write_text(("lanmate-autopull-payload-" + "z" * 100 + "\n") * 7000, encoding="utf-8")
    export_dest = WORK / "e2e_export_reg.txt"
    export_dest.unlink(missing_ok=True)
    trace_file = WORK / "reg_trace.txt"

    env = dict(os.environ)
    env.pop("LANMATE_NODE_ID", None)
    env.update(LANMATE_UDP_PORT="45110", LANMATE_TCP_PORT="45111", LANMATE_HTTP_PORT="45112", LANMATE_CONFIG_DIR=str(cfg_dir),
               LANMATE_REUSE_PORT="1")  # macOS / Linux：应用和探针绑同一个发现端口需要它
    pen = dict(env, PROBE_KEEP_SECS="900", PROBE_WAIT_USER="E2E-Tester", LANMATE_NODE_ID="probe-e2e-node",
               PROBE_HTTP_PORT="45113", PROBE_TCP_PORT="45115", PROBE_ROOT=str(probe_root))
    for k in ("PROBE_NUDGE", "PROBE_VOICE", "PROBE_VOICE_MS", "PROBE_EXTRA_DELAY", "PROBE_CTL"):
        pen.pop(k, None)

    ps = Proc()
    page = Page(trace_file)
    # 上一轮的输出不能带进来：日志是追加写的，旧记录会让「收到 xxx」之类的断言提前命中
    for f in ("reg_app.out", "reg_probe.out"):
        (WORK / f).unlink(missing_ok=True)
    try:
        ps.app = spawn([str(app_bin), "--e2e-steps", f"--e2e-autodispatch={dispatch}", f"--e2e-drop={drop}",
                        f"--e2e-export={export_dest}", f"--e2e-trace-file={trace_file}"], env, WORK / "reg_app.out")
        time.sleep(2.5)
        ps.probe = spawn([str(probe_bin)], pen, WORK / "reg_probe.out")
        if not page.wait("E2E:", 60):
            check("应用启动并开始执行", False, "60 秒内没有读到任何轨迹（应用可能没有启动，看 tools/e2e_mac/reg_app.out）")
            return
        check("应用启动并开始执行", True)

        # 发现（绑定顺序偶发导致互相看不到时，重启探针一次）
        seen = page.wait("测试-悟空", 30)
        if not seen:
            print("没看到探针 -> 重启探针", flush=True)
            ps.probe.terminate(); ps.probe.wait(5)
            ps.probe = spawn([str(probe_bin)], pen, WORK / "reg_probe.out")
            seen = page.wait("测试-悟空", 30)
        check("R1 对端发现（探针出现在机器列表）", seen, "最后一条轨迹：" + (page.read()[0][-1] if page.read()[0] else "无"))

        # ---- 分发链路（执行器最先跑）----
        check("R7b 探针自动接收分发文件", poll_log(plog, r"\[pull\] 自动接收完成", 60))
        # 探针按「自己所在位置」推算仓库根目录，没改名时接收目录在仓库的 tools/probe_recv 下
        probe_recv = [probe_root / "tools" / "probe_recv", ROOT / "tools" / "probe_recv"]
        check("R7c 分发文件落到探针磁盘", any((d / "e2e_dispatch_test.txt").is_file() for d in probe_recv))
        check("R2a 探针 → 应用消息送达并收到回执", poll_log(plog, r"\[3\] TCP 消息已送达并收到回执", 30))

        # ---- 聊天 + 粘贴 ----
        check("R2b 聊天消息送达探针", poll_log(plog, r"hello-lanmate-e2e", 60))
        page.assert_at("at-paste", r"hello-lanmate-e2e", "R2c 消息气泡渲染")
        page.assert_at("at-paste", r"将随消息一起发送", "R4 粘贴附件条渲染（Ctrl+V 路径）")
        page.assert_at("at-emoji", r"QQ 经典", "R3 表情面板打开（QQ 表情包）")
        check("R4b 拖拽发送的文件送达探针", poll_log(plog, r"FILE\|f-[^|]+\|e2e_drop_file\.txt", 60))

        # ---- 文件站 / 下载 / 传输 / 分发 / 设置 ----
        page.assert_at("at-fs", r"1\.png", "R5 文件站显示探针的共享文件")
        page.assert_at("at-download", r"传输完成|1\.png", "R6 下载完成")
        page.assert_at("at-transfers", r"1\.png", "R9 传输完成列表含 1.png")
        check("R9b 完成记录带本地路径", page.wait(r"v82-path:\S", 20))
        check("R20 收件箱登记了下载的文件及路径", page.wait("inbox-ok", 20))
        page.assert_at("at-dispatch", r"已送达", "R7d 分发页显示已送达")
        page.assert_at("at-settings", r"关于", "R8 设置弹窗渲染（关于）")
        shot_window(WORK / "settings.png")
        # ---- v0.18 节点身份认证 ----
        check("V18a 设置页有「只信任已验证的设备」开关", page.wait("v18-strict-switch-present", 20))
        check("V18b 该开关默认关闭", page.wait("v18-strict-switch-off-by-default", 10))
        check("V18c 对端身份带公钥（签名已验证）", page.wait("v18-peer-verified", 20))
        check("V18d 信任设备按公钥记录", page.wait("v18-trust-key-ok", 20))
        check("V18e 严格模式可打开", page.wait("v18-strict-on-ok", 10))
        check("V18f 严格模式下已验证的对端仍在线", page.wait("v18-strict-keeps-verified", 20))
        check("V18g 严格模式可关闭", page.wait("v18-strict-off-ok", 10))
        check("V18h 取消信任后列表清空", page.wait("v18-untrust-ok", 10))
        # ---- v0.18：设备备注 ----
        check("V18i 设置备注后机器列表显示备注并带出原名", page.wait("v18b-remark-ok", 20))
        if page.wait("v18b-remark-view", 10):
            time.sleep(1)
            shot_window(WORK / "remark.png")
        check("V18j 公钥对不上的备注不显示", page.wait("v18b-remark-keycheck-ok", 10))
        check("V18k 清除备注后恢复对方的名字", page.wait("v18b-remark-clear-ok", 10))
        page.assert_at("at-deploy", r"目标电脑", "R19 软件部署页渲染")
        check("R19b 部署页列出在线设备", page.wait("deploy-targets-ok", 20))

        check("R10 公告广播到达探针", poll_log(plog, r"\[notice\] 收到公告（E2E-Tester）", 60))
        check("R11 快捷短语走真实发送路径", poll_log(plog, r"E2E测试短语", 60))
        check("R12 群发图片到达探针", poll_log(plog, r"IMG\|f-[^|]+\|[^|]+\.png\|\d+", 60))
        ok = False
        for _ in range(40):
            c = log_text(export_dest)
            if "LANMate 聊天记录" in c and "hello-lanmate-e2e" in c:
                ok = True
                break
            time.sleep(2)
        check("R13 聊天导出内容正确", ok, f"导出文件{'不存在' if not export_dest.exists() else '内容不对'}")

        check("R16 短语按钮打开渲染出的菜单", page.wait("v71-phrase-menu-ok", 180))
        check("R17 png 文件消息渲染成图片气泡", page.wait("v71-imgfile-ok", 60))
        if IS_WIN:
            check("R18 NEEDUPD 更新包自动下载到探针", poll_log(plog, r"\[upd\] 更新包下载完成：LANMate-[\d.]+\.exe", 90))
        else:
            check("R18 NEEDUPD 更新包自动下载到探针（仅 Windows 支持，跳过）", True)

        ok = False
        for _ in range(90):
            if page.wait(r"E2E测试短语", 0.1) and not page.wait(r"(?m)^undefined\s*$", 0.1):
                ok = True
                break
            time.sleep(2)
        check("R2d 会话预览不是 undefined", ok)
        done = page.wait("E2E:done", 90)
        errs = [l for l in page.read()[0] if re.search(r"E2E:.*ERR", l)]
        if errs:
            print("执行器报错：" + "；".join(errs), flush=True)
        check("R15 执行器完整跑完（到 done，且无 ERR）", done and not errs, "没走到 done" if not done else "")
    finally:
        ps.stop_all()
        print(f"TOTAL: {len(PASS)} pass, {len(FAIL)} fail", flush=True)
        lines = ["===== 无头回归（主流程）结果 ====="] + [f"PASS {n}" for n in PASS] + [f"FAIL {n}" for n in FAIL]
        lines.append(f"TOTAL: {len(PASS)} pass, {len(FAIL)} fail")
        (WORK / "main_report.txt").write_text("\n".join(lines), encoding="utf-8")


# ---------- 互动功能回归 ----------

def tone_wav(path):
    rate, n = 16000, int(16000 * 1.5)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate)
        w.writeframes(b"".join(struct.pack("<h", int(12000 * math.sin(2 * math.pi * 440 * i / rate))) for i in range(n)))


def run_interactive(app_bin, probe_bin):
    print("===== LANMate 互动功能回归（无头） =====", flush=True)
    WORK.mkdir(parents=True, exist_ok=True)
    cfg_dir, recv_dir, probe_root = WORK / "nv_config", WORK / "nv_recv", WORK / "nv_root"
    for d in (cfg_dir, recv_dir, probe_root / "tools" / "probe_recv"):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
    (cfg_dir / "config.json").write_text(json.dumps({"nickname": "E2E-Tester", "recv_dir": str(recv_dir)}), encoding="utf-8")
    plog = [probe_root / "tools" / "probe.log", WORK / "nv_probe.out"]
    wav = WORK / "nv_voice_sample.wav"
    tone_wav(wav)
    trace_file = WORK / "nv_trace.txt"

    env = dict(os.environ)
    env.update(LANMATE_UDP_PORT="44110", LANMATE_TCP_PORT="44111", LANMATE_HTTP_PORT="44112", LANMATE_CONFIG_DIR=str(cfg_dir),
               LANMATE_REUSE_PORT="1")
    base = dict(env, PROBE_KEEP_SECS="600", PROBE_WAIT_USER="E2E-Tester", LANMATE_NODE_ID="probe-nv-node",
                PROBE_ROOT=str(probe_root), PROBE_HTTP_PORT="44113", PROBE_TCP_PORT="44115")
    ctl = "RING;;ROOM|大家好，这是聊天室联测;;FREQ|本周周报;;CLIP|剪贴板接力测试文本;;POWER|lock;;WALLIMG|probe-wall.png|{base};;DRAW|S|probe-1|1|1|1000,1000;9000,9000;;DRAW|E|probe-1;;DRAW|G|苹果"

    def start_app():
        e = dict(env); e.pop("LANMATE_NODE_ID", None)
        ps.app = spawn([str(app_bin), "--e2e-interactive", f"--e2e-trace-file={trace_file}"], e, WORK / "nv_app.out")

    def start_probe(extras):
        e = dict(base)
        if extras:
            e.update(PROBE_NUDGE="1", PROBE_VOICE=str(wav), PROBE_VOICE_MS="3000", PROBE_EXTRA_DELAY="40", PROBE_CTL=ctl)
        ps.probe = spawn([str(probe_bin)], e, WORK / "nv_probe.out")

    ps = Proc()
    page = Page(trace_file)
    for f in ("nv_app.out", "nv_probe.out"):
        (WORK / f).unlink(missing_ok=True)
    try:
        start_app()
        time.sleep(2.5)
        start_probe(True)
        if not page.wait("E2E:", 60):
            check("应用启动并开始执行", False, "60 秒内没有读到任何轨迹（看 tools/e2e_mac/nv_app.out）")
            return
        w, pl = page.wait, (lambda pat, t: poll_log(plog, pat, t, 1.0))
        check("H1 应用发现了探针", w(r"E2E:iv-peer", 40))
        check("H2 打开了与探针的聊天", w(r"E2E:iv-chat:ok", 20))
        check("H3 抖一抖到达探针", pl(r"NUDGE\|", 15))
        check("H4 自己的抖动记录显示出来", w(r"E2E:iv-nudge:true", 10))
        check("H5 语音消息到达探针并被下载", pl(r"\[voice\] 自动接收完成", 40))
        vf = next((f for d in (ROOT / "tools" / "probe_recv", probe_root / "tools" / "probe_recv", recv_dir) for f in d.glob("*.webm")), None)
        valid = bool(vf and vf.stat().st_size > 1000 and vf.read_bytes()[:4] == b"\x1a\x45\xdf\xa3")
        check("H6 录到的语音是真正的 webm 音频", valid, f"接收目录里的 webm：{vf.name if vf else '无'}")
        check("H7 语音气泡显示", w(r"E2E:iv-voice:true", 15))
        check("H8 机器可标记 / 取消标记为「我的设备」", w(r"E2E:iv-mydev:true", 15) and w(r"E2E:iv-mydev-off:true", 10))
        check("H9 找电脑请求到达探针", pl(r"CTL\|RING", 15))
        check("H10 收取文件请求到达探针", pl(r"CTL\|FREQ\|联测收取请求", 15))
        check("H11 锁屏与关机请求到达探针", pl(r"CTL\|POWER\|lock", 10) and pl(r"CTL\|POWER\|off", 10))
        check("H24 测速请求到达探针", pl(r"\[in\] 收到消息：CTL\|SPEED\s", 30))
        check("H25 应用下载测速数据并给出测得的速率", w(r"E2E:iv-speed:[0-9]+\.[0-9]", 90))
        check("H26 测速临时数据两边都清理干净", pl(r"\[speed\] 测速结束", 30) and not any(recv_dir.glob("测速数据*")))
        check("H27 文件站显示浏览器地址的二维码", w(r"E2E:iv-qr:true", 20))
        check("H28 大屏模式打开", w(r"E2E:iv-wall-open:true", 20))
        check("H12 聊天室消息到达探针", pl(r"CTL\|ROOM\|房间消息联测", 15))
        check("H13 投票广播到探针", pl(r"CTL\|POLL\|.*午饭吃什么", 15))
        check("H14 探针的投票回到发起人", pl(r"\[ctl\] 已投票", 30))
        check("H15 票数更新为 1 并重新广播", pl(r'\[ctl\] 收到投票/接龙：.*"n":1', 20) and w(r"E2E:iv-tally", 20))
        check("H23 接龙广播，发起人收到参与者的接龙", pl(r"CTL\|POLL\|.*周五团建报名", 15) and pl(r"\[ctl\] 已接龙", 30) and w(r"E2E:iv-chain-joined", 40))
        check("H16 「找电脑」整屏提示显示本机信息", w(r"E2E:iv-ring:true", 150))
        check("H17 探针发来的聊天室消息显示出来", w(r"E2E:iv-room-in", 40))
        check("H18 探针的收取文件请求弹出发送界面", w(r"E2E:iv-freq:true", 40))
        check("H19 探针发来的剪贴板先询问再写入", w(r"E2E:iv-clip", 40))
        check("H20 探针的锁屏请求先确认、可拒绝", w(r"E2E:iv-power:true", 40))
        check("H30 投到大屏的照片被探针收到", pl(r"WALLIMG\|probe-wall", 10))
        check("H21 所有入站互动处理完毕", w(r"E2E:iv-done|E2E:iv-end:", 120))
        check("H33 画板打开并有画布", w(r"E2E:iv-board:true", 30))
        check("H34 探针画的笔画渲染到画板上", pl(r"DRAW\|S\|probe-1", 20) and w(r"E2E:iv-draw-side:", 90))
        check("H35 猜中时每块画板都庆祝", pl(r"DRAW\|G\|苹果", 20) and w(r"E2E:iv-draw-right:苹果", 60))
        check("H36 能列出本机网卡", w(r"E2E:iv-nic-list:true", 20))
        check("H37 选择网卡后对外地址随之改变", w(r"E2E:iv-nic-set:true", 20))
        check("H31 大屏窗口按请求关闭", w(r"E2E:iv-wall-closed:true", 120))
        (WORK / "probe-first.log").write_text(log_text(plog), encoding="utf-8")

        # ---- 重启后：聊天记录里的抖动与语音应恢复 ----
        ps.stop_all()
        start_app()
        time.sleep(2.5)
        start_probe(False)
        check("H22 重启后抖动与语音气泡从聊天记录恢复", w(r"E2E:iv-history:nudge-ok/voice-ok", 60))
        if not IS_WIN:
            print("说明：H29（大屏弹幕）、H32（大屏窗口关闭后消失）在 Windows 上靠读独立窗口的文字 / 句柄判定，"
                  "其它平台没有这个接口，请对照截图 tools/e2e_mac/*.png 人工确认。", flush=True)
    finally:
        ps.stop_all()
        print(f"TOTAL: {len(PASS)} pass, {len(FAIL)} fail", flush=True)
        lines = ["===== 互动功能回归（无头）结果 ====="] + [f"PASS {n}" for n in PASS] + [f"FAIL {n}" for n in FAIL]
        lines.append(f"TOTAL: {len(PASS)} pass, {len(FAIL)} fail")
        (WORK / "interactive_report.txt").write_text("\n".join(lines), encoding="utf-8")


def main():
    ap = argparse.ArgumentParser(description="LANMate 无头回归（macOS / Linux）")
    ap.add_argument("suite", choices=["main", "interactive", "all"])
    args = ap.parse_args()
    app_bin, probe_bin = find_binaries()
    kill_leftovers(app_bin, probe_bin)
    if args.suite in ("main", "all"):
        run_main(app_bin, probe_bin)
    if args.suite in ("interactive", "all"):
        PASS.clear(); FAIL.clear()
        run_interactive(app_bin, probe_bin)


if __name__ == "__main__":
    main()
