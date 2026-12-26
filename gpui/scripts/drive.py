#!/usr/bin/env python3
"""Send commands to the waydrv.py virtual-input daemon.

Usage:
    python3 gpui/scripts/drive.py "click 960 590" "sleep 0.5" "key ESC"
    python3 gpui/scripts/drive.py "combo ALT+TAB" "type my_double"

Each argument is one waydrv.py protocol command; see waydrv.py for the full
command list. Set $WAYDRV_SOCK to use a socket path other than
/tmp/opencode/waydrv.sock.
"""
import os
import socket
import sys

SOCK = os.environ.get('WAYDRV_SOCK', '/tmp/opencode/waydrv.sock')


def main():
    if len(sys.argv) < 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        s.connect(SOCK)
    except OSError as e:
        print(f'cannot connect to waydrv daemon at {SOCK}: {e}', file=sys.stderr)
        print('start it with: python3 gpui/scripts/waydrv.py &', file=sys.stderr)
        return 1
    f = s.makefile('rw')
    failed = False
    for arg in sys.argv[1:]:
        f.write(arg + '\n')
        f.flush()
        resp = f.readline().strip()
        if resp != 'ok':
            print('ERR', arg, resp, file=sys.stderr)
            failed = True
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
