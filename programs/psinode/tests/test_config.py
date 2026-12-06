#!/usr/bin/python

import testutil
import unittest
import subprocess
import tempfile
import os
import time
from pathlib import Path
from services import XAdmin

# Lines of a config file that are not part of the host configuration which
# x-admin shows and edits: an operator's comment, and options the node
# reads when it starts.
KEPT_LINES = ['# kept: a comment of the operator', 'usage-window = 1800', 'ui-events = off']

def add_config_lines(node, lines):
    """Adds top-level lines to the config file of a node that is not running."""
    path = os.path.join(node.dir, 'config')
    with open(path) as f:
        head, sep, rest = f.read().partition('\n[logger.stderr]')
    with open(path, 'w') as f:
        f.write(head + '\n'.join(lines) + '\n' + sep + rest)

def read_config(node):
    with open(os.path.join(node.dir, 'config')) as f:
        return f.read()

def wait_for(what, cond, timeout=20):
    deadline = time.monotonic() + timeout
    while True:
        value = cond()
        if value:
            return value
        if time.monotonic() > deadline:
            raise AssertionError('timed out waiting for ' + what)
        time.sleep(0.1)

def change_http_timeout(test, node, microseconds, text):
    """Changes one option through x-admin and returns the config file the node wrote."""
    admin = XAdmin(node)
    config = admin.get_config()
    config['http_timeout'] = microseconds
    admin.set_config(config)
    test.assertEqual(admin.get_config()['http_timeout'], microseconds)
    line = '\nhttp-timeout = %s\n' % text
    return wait_for('the config file to be rewritten', lambda: (lambda t: t if line in t else None)(read_config(node)))

class TestConfig(unittest.TestCase):
    @testutil.psinode_test
    def test_database_cache_policy(self, cluster):
        a = cluster.make_node(database_cache_policy='disabled')
        a.shutdown()
        a.start(database_cache_policy='disabled')
        a.shutdown()
        a.start(database_cache_policy='disabled')

    @testutil.psinode_test
    def test_removed_database_cache_size_is_rejected(self, cluster):
        with tempfile.TemporaryDirectory() as directory:
            executable = cluster.node_kw.get('executable', 'psinode')
            result = subprocess.run([executable, directory, '--database-cache-size', '256MiB'],
                                    capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('replace it with database-cache-policy=disabled', result.stderr)
            self.assertFalse((Path(directory) / 'psibase-storage-format').exists())

    # gofractally/psibase#2389: a change of one option through x-admin
    # rewrites the config file. It commented out every line that the
    # rewrite did not know by name (usage-*, ui-events, ..., and the
    # harness's own usage-flush-interval).
    @testutil.psinode_test
    def test_rewrite_keeps_the_lines_it_does_not_own(self, cluster):
        a = cluster.make_node(start=False)
        add_config_lines(a, KEPT_LINES)
        before = read_config(a)
        a.start()
        after = change_http_timeout(self, a, 7000000, '7 s')
        for line in KEPT_LINES + ['usage-flush-interval = 1', 'mount  = $PSIBASE_DATADIR/packages']:
            self.assertIn('\n' + line + '\n', after)
        self.assertNotIn('# usage-window', after)
        # The order of the lines that were there is the same.
        kept = [line for line in before.split('\n') if line in after.split('\n')]
        self.assertEqual(kept, [line for line in after.split('\n') if line in kept])

    # gofractally/psibase#2389: a key of the config file that neither the
    # node nor x-admin knows stopped the node ("Unknown option: ..."). It is
    # warned about, and the line stays when the file is rewritten.
    @testutil.psinode_test
    def test_unknown_key_does_not_stop_the_node(self, cluster):
        a = cluster.make_node(start=False)
        add_config_lines(a, ['no-such-option = 1'])
        a.start()
        with open(a.logpath) as f:
            self.assertIn('Unknown option in the config file: no-such-option', f.read())
        after = change_http_timeout(self, a, 7000000, '7 s')
        self.assertIn('\nno-such-option = 1\n', after)
        a.shutdown()
        a.start()
        self.assertEqual(XAdmin(a).get_config()['http_timeout'], 7000000)

    # A restart asked for through x-admin starts the node again on the
    # config file as it was rewritten.
    @testutil.psinode_test
    def test_change_sticks_across_a_restart(self, cluster):
        a = cluster.make_node(start=False)
        add_config_lines(a, KEPT_LINES)
        a.start()
        after = change_http_timeout(self, a, 7000000, '7 s')
        with XAdmin(a).post('/shutdown', json={'restart': True}) as reply:
            reply.raise_for_status()
        def restarted():
            with open(a.logpath) as f:
                return ': Restart\n' in f.read()
        wait_for('the node to restart', restarted)
        a._wait_for_startup()
        self.assertEqual(XAdmin(a).get_config()['http_timeout'], 7000000)
        self.assertEqual(read_config(a), after)

    # A pipe logger set through PUT /config. Its command is run by
    # /bin/sh as the node's user.
    #
    # The C++ node: it takes the document and runs the command. This is
    # what it has always done; the test records it, it does not say it is
    # right (gofractally/psibase#2389: "may pipe loggers and file-logger
    # paths ever be set over HTTP?" is the owner's to decide).
    # The Rust node: refused (403), nothing runs; a pipe logger is set in
    # the config file or on the command line.
    @testutil.psinode_test
    def test_pipe_logger_set_over_http(self, cluster):
        a = cluster.make_node()
        marker = os.path.join(a.dir, 'pipe-logger-ran')
        admin = XAdmin(a)
        config = admin.get_config()
        config['loggers']['shell'] = {'type': 'pipe', 'filter': 'Severity >= info', 'format': '{Message}',
                                      'command': 'touch %s; cat > /dev/null' % marker}
        rust = 'psinode-rs' in os.path.basename(a.executable)
        with admin.put('/config', json=config) as reply:
            if rust:
                self.assertEqual(reply.status_code, 403)
                self.assertIn('logger "shell"', reply.text)
            else:
                self.assertEqual(reply.status_code, 200)
        if rust:
            time.sleep(2)
            self.assertFalse(os.path.exists(marker))
            self.assertNotIn('shell', admin.get_config()['loggers'])
            self.assertNotIn('[logger.shell]', read_config(a))
        else:
            wait_for('the command of the pipe logger to run', lambda: os.path.exists(marker))
            self.assertIn('[logger.shell]', read_config(a))

if __name__ == '__main__':
    testutil.main()
