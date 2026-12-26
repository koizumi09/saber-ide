#!/usr/bin/env python3
"""Minimal uinput virtual mouse+keyboard daemon for driving the GPUI app on Wayland.

Linux/Wayland does not let X11 tools (xdotool) inject input into native Wayland
surfaces. This daemon creates a single virtual input device via /dev/uinput and
exposes a tiny line-oriented unix socket protocol for pointer and keyboard input.
It uses only the Python standard library.

Usage:
    python3 gpui/scripts/waydrv.py [/path/to/waydrv.sock]

The socket path defaults to $WAYDRV_SOCK or /tmp/opencode/waydrv.sock.
Screen dimensions for absolute pointer mapping default to 1920x1080 and can be
overridden with $WAYDRV_SCREEN=WIDTHxHEIGHT.

Protocol (one command per line, reply is "ok" or "error: ..."):
    move X Y              absolute pointer move (screen pixels)
    click X Y [btn]       move + click (btn: left|right|middle, default left)
    down [btn] / up [btn] press/release a mouse button
    scroll N              wheel, positive = up
    key NAME              tap a key (e.g. ENTER, ESC, TAB, A, F5)
    combo MOD+KEY         hold modifiers, tap key (e.g. CTRL+S, ALT+TAB)
    type TEXT             type ASCII text
    sleep SECONDS
    quit

See gpui/scripts/drive.py for a CLI client and AGENTS.md ("Driving the live
Wayland app with the virtual-input daemon") for the full workflow.
"""
import fcntl
import os
import socket
import struct
import sys
import time

UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502
UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_SET_RELBIT = 0x40045566
UI_SET_ABSBIT = 0x40045567
EV_SYN, EV_KEY, EV_REL, EV_ABS = 0, 1, 2, 3
ABS_X, ABS_Y = 0, 1
REL_X, REL_Y, REL_WHEEL = 0, 1, 8
SYN_REPORT = 0

DEFAULT_SOCK = os.environ.get("WAYDRV_SOCK", "/tmp/opencode/waydrv.sock")
_screen = os.environ.get("WAYDRV_SCREEN", "1920x1080")
SCREEN_W, SCREEN_H = (int(v) for v in _screen.lower().split("x"))

KEYMAP = {
    'ESC': 1, '1': 2, '2': 3, '3': 4, '4': 5, '5': 6, '6': 7, '7': 8, '8': 9,
    '9': 10, '0': 11, 'MINUS': 12, 'EQUAL': 13, 'BACKSPACE': 14, 'TAB': 15,
    'Q': 16, 'W': 17, 'E': 18, 'R': 19, 'T': 20, 'Y': 21, 'U': 22, 'I': 23,
    'O': 24, 'P': 25, 'LEFTBRACE': 26, 'RIGHTBRACE': 27, 'ENTER': 28,
    'LEFTCTRL': 29, 'A': 30, 'S': 31, 'D': 32, 'F': 33, 'G': 34, 'H': 35,
    'J': 36, 'K': 37, 'L': 38, 'SEMICOLON': 39, 'APOSTROPHE': 40, 'GRAVE': 41,
    'LEFTSHIFT': 42, 'BACKSLASH': 43, 'Z': 44, 'X': 45, 'C': 46, 'V': 47,
    'B': 48, 'N': 49, 'M': 50, 'COMMA': 51, 'DOT': 52, 'SLASH': 53,
    'RIGHTSHIFT': 54, 'LEFTALT': 56, 'SPACE': 57, 'CAPSLOCK': 58,
    'F1': 59, 'F2': 60, 'F3': 61, 'F4': 62, 'F5': 63, 'F6': 64, 'F7': 65,
    'F8': 66, 'F9': 67, 'F10': 68, 'F11': 87, 'F12': 88,
    'UP': 103, 'LEFT': 105, 'RIGHT': 106, 'DOWN': 108, 'DELETE': 111,
    'HOME': 102, 'END': 107, 'PAGEUP': 104, 'PAGEDOWN': 109,
    'LEFTMETA': 125, 'RIGHTCTRL': 97, 'RIGHTALT': 100,
}
KEYMAP.update({'ALT': 56, 'CTRL': 29, 'SHIFT': 42, 'SUPER': 125, 'META': 125})
BTN = {'left': 272, 'right': 273, 'middle': 274}
SHIFT_KEYS = {
    '!': ('1',), '@': ('2',), '#': ('3',), '$': ('4',), '%': ('5',),
    '^': ('6',), '&': ('7',), '*': ('8',), '(': ('9',), ')': ('0',),
    '_': ('MINUS',), '+': ('EQUAL',), '{': ('LEFTBRACE',), '}': ('RIGHTBRACE',),
    '|': ('BACKSLASH',), ':': ('SEMICOLON',), '"': ('APOSTROPHE',),
    '~': ('GRAVE',), '<': ('COMMA',), '>': ('DOT',), '?': ('SLASH',),
}
SHIFT_MAP = {
    '-': 'MINUS', '=': 'EQUAL', '[': 'LEFTBRACE', ']': 'RIGHTBRACE',
    '\\': 'BACKSLASH', ';': 'SEMICOLON', "'": 'APOSTROPHE', '`': 'GRAVE',
    ',': 'COMMA', '.': 'DOT', '/': 'SLASH', ' ': 'SPACE',
}


def emit(fd, etype, code, value):
    now = time.time()
    sec = int(now)
    usec = int((now - sec) * 1e6)
    os.write(fd, struct.pack('llHHi', sec, usec, etype, code, value))


def syn(fd):
    emit(fd, EV_SYN, SYN_REPORT, 0)


class Device:
    def __init__(self):
        self.fd = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)
        for etype in (EV_KEY, EV_REL, EV_ABS):
            fcntl.ioctl(self.fd, UI_SET_EVBIT, etype)
        for code in set(KEYMAP.values()):
            fcntl.ioctl(self.fd, UI_SET_KEYBIT, code)
        for code in BTN.values():
            fcntl.ioctl(self.fd, UI_SET_KEYBIT, code)
        for code in (REL_X, REL_Y, REL_WHEEL):
            fcntl.ioctl(self.fd, UI_SET_RELBIT, code)
        for code in (ABS_X, ABS_Y):
            fcntl.ioctl(self.fd, UI_SET_ABSBIT, code)
        # Legacy uinput_user_dev layout: name[80], input_id, ff_effects_max,
        # absmax[64], absmin[64], absfuzz[64], absflat[64]
        name = b'saber-agent-vmouse'.ljust(80, b'\0')
        absmax = [0] * 64
        absmax[ABS_X] = SCREEN_W - 1
        absmax[ABS_Y] = SCREEN_H - 1
        zeros = [0] * 64
        devdesc = (name + struct.pack('HHHH', 0x1F, 0x1, 0x1, 0x1)
                   + struct.pack('I', 0)
                   + struct.pack('64i', *absmax)
                   + struct.pack('64i', *zeros)
                   + struct.pack('64i', *zeros)
                   + struct.pack('64i', *zeros))
        os.write(self.fd, devdesc)
        fcntl.ioctl(self.fd, UI_DEV_CREATE)
        time.sleep(0.25)
        self.x, self.y = SCREEN_W // 2, SCREEN_H // 2
        emit(self.fd, EV_ABS, ABS_X, self.x)
        emit(self.fd, EV_ABS, ABS_Y, self.y)
        syn(self.fd)

    def move(self, x, y):
        x = max(0, min(SCREEN_W - 1, int(x)))
        y = max(0, min(SCREEN_H - 1, int(y)))
        self.x, self.y = x, y
        emit(self.fd, EV_ABS, ABS_X, x)
        emit(self.fd, EV_ABS, ABS_Y, y)
        syn(self.fd)

    def button(self, code, down):
        emit(self.fd, EV_KEY, code, 1 if down else 0)
        syn(self.fd)

    def click(self, x, y, btn='left'):
        self.move(x, y)
        time.sleep(0.06)
        self.button(BTN[btn], True)
        time.sleep(0.04)
        self.button(BTN[btn], False)
        time.sleep(0.06)

    def scroll(self, amount):
        for _ in range(abs(amount)):
            emit(self.fd, EV_REL, REL_WHEEL, 1 if amount > 0 else -1)
            syn(self.fd)

    def tap(self, key):
        code = KEYMAP[key]
        emit(self.fd, EV_KEY, code, 1)
        syn(self.fd)
        time.sleep(0.02)
        emit(self.fd, EV_KEY, code, 0)
        syn(self.fd)

    def key(self, name):
        self.tap(name.upper())

    def combo(self, spec):
        parts = [p.upper() for p in spec.split('+')]
        mods = parts[:-1]
        key = parts[-1]
        for m in mods:
            emit(self.fd, EV_KEY, KEYMAP[m], 1)
        syn(self.fd)
        time.sleep(0.02)
        self.tap(key)
        for m in reversed(mods):
            emit(self.fd, EV_KEY, KEYMAP[m], 0)
        syn(self.fd)

    def type_text(self, text):
        for ch in text:
            if ch.isalpha():
                if ch.isupper():
                    self._shift_tap(ch)
                else:
                    self.tap(ch.upper())
            elif ch in SHIFT_KEYS:
                self._shift_tap(SHIFT_KEYS[ch][0])
            elif ch in SHIFT_MAP:
                self.tap(SHIFT_MAP[ch])
            elif ch.isdigit():
                self.tap(ch)
            else:
                raise ValueError(f'unsupported char {ch!r}')
            time.sleep(0.015)

    def _shift_tap(self, key):
        emit(self.fd, EV_KEY, KEYMAP['LEFTSHIFT'], 1)
        syn(self.fd)
        time.sleep(0.015)
        self.tap(key)
        emit(self.fd, EV_KEY, KEYMAP['LEFTSHIFT'], 0)
        syn(self.fd)

    def close(self):
        try:
            fcntl.ioctl(self.fd, UI_DEV_DESTROY)
        except OSError:
            pass


def main():
    sock_path = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_SOCK
    if os.path.exists(sock_path):
        os.unlink(sock_path)
    dev = Device()
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(sock_path)
    srv.listen(4)
    print('ready', flush=True)
    try:
        while True:
            conn, _ = srv.accept()
            f = conn.makefile('rw')
            for line in f:
                line = line.strip()
                if not line or line.startswith('#'):
                    continue
                if line == 'quit':
                    return
                try:
                    parts = line.split(' ', 1)
                    cmd = parts[0]
                    arg = parts[1] if len(parts) > 1 else ''
                    if cmd == 'move':
                        x, y = arg.split()
                        dev.move(float(x), float(y))
                    elif cmd == 'click':
                        xs = arg.split()
                        dev.click(float(xs[0]), float(xs[1]),
                                  xs[2] if len(xs) > 2 else 'left')
                    elif cmd == 'down':
                        dev.button(BTN[arg or 'left'], True)
                    elif cmd == 'up':
                        dev.button(BTN[arg or 'left'], False)
                    elif cmd == 'scroll':
                        dev.scroll(int(arg))
                    elif cmd == 'key':
                        dev.key(arg)
                    elif cmd == 'combo':
                        dev.combo(arg)
                    elif cmd == 'type':
                        dev.type_text(arg)
                    elif cmd == 'sleep':
                        time.sleep(float(arg))
                    else:
                        raise ValueError(f'unknown command {cmd!r}')
                    f.write('ok\n')
                    f.flush()
                except Exception as e:
                    f.write(f'error: {e}\n')
                    f.flush()
    finally:
        dev.close()
        srv.close()
        try:
            os.unlink(sock_path)
        except OSError:
            pass


if __name__ == '__main__':
    main()
