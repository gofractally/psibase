#!/usr/bin/env python3
"""A PSEUDO-TERMINAL for plugin-upgrade-terminal.mjs (Node has none of its own).

    python3 -I plugin-upgrade-terminal-pty.py <columns> <rows> <program> [argument ...]

The program runs as a person's terminal runs it: in a session of its own whose controlling terminal is the
pseudo-terminal's slave, which is its standard input, output and error, with a window of the size given. What
this process reads on ITS standard input is written to the terminal as it is (the bytes a keyboard sends); what
the program writes to the terminal is written to this process's standard output as it is.

WHEN ITS STANDARD INPUT ENDS the terminal's window is closed (the master goes: a hang-up), and it waits for the
program, which it started and nobody else. Its exit status is the program's (128 + the signal that ended it).
"""
import fcntl
import os
import select
import struct
import sys
import termios


def write_all(fd, data):
    while data:
        try:
            data = data[os.write(fd, data):]
        except InterruptedError:
            pass


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    cols, rows, command = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]
    master, slave = os.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, cols, 0, 0))
    pid = os.fork()
    if pid == 0:
        os.setsid()
        fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
        for fd in (0, 1, 2):
            os.dup2(slave, fd)
        os.close(master)
        if slave > 2:
            os.close(slave)
        os.execvp(command[0], command)
    os.close(slave)
    keyboard = True
    while True:
        ready = select.select([master] + ([0] if keyboard else []), [], [])[0]
        if master in ready:
            try:
                data = os.read(master, 1 << 16)
            except OSError:
                data = b''
            if not data:
                break
            try:
                write_all(1, data)
            except OSError:
                break
        if 0 in ready:
            data = os.read(0, 1 << 16)
            if not data:
                break
            write_all(master, data)
    # The window is closed: the program is told by the terminal itself (a hang-up).
    os.close(master)
    status = os.waitpid(pid, 0)[1]
    sys.exit(128 + os.WTERMSIG(status) if os.WIFSIGNALED(status) else os.WEXITSTATUS(status))


main()
