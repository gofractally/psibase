#!/usr/bin/env python3
"""detach.py <pid-file> <log-file> <cwd> <command...>: runs the command in a session of its own (it outlives the
terminal that started it), its output appended to the log, its pid written to the pid file."""
import os, sys
pid_file, log_file, cwd = sys.argv[1:4]; command = sys.argv[4:]
if os.fork():
    os._exit(0)
os.setsid()
child = os.fork()
if child:
    open(pid_file, 'w').write('%d\n' % child)
    os._exit(0)
os.chdir(cwd)
null = os.open(os.devnull, os.O_RDONLY); out = os.open(log_file, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)
os.dup2(null, 0); os.dup2(out, 1); os.dup2(out, 2)
os.execvp(command[0], command)
