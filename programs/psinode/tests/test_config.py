#!/usr/bin/python

import testutil
import unittest
import subprocess
import tempfile
import os
import re
import socket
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

def refused(what):
    """The answer to a PUT /config that sets what only the operator may set."""
    return ('host config refused: ' + what +
            ": it can be set in the node's config file or on its command line only, not through x-admin")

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

    # What a document that arrives over HTTP may not set
    # (gofractally/psibase#2389, #2533): a pipe logger's command is run by
    # /bin/sh as the node's user, a file logger writes where it is told, a
    # local logger writes to the socket it is told, and a PKCS #11 module
    # is a library the node loads. They are the operator's to set, in the
    # config file or on the command line. A PUT /config that sets one is
    # refused (403) with the reason, and nothing of it happens. Both nodes,
    # the same words.
    @testutil.psinode_test
    def test_pipe_logger_set_over_http(self, cluster):
        a = cluster.make_node()
        marker = os.path.join(a.dir, 'pipe-logger-ran')
        admin = XAdmin(a)
        config = admin.get_config()
        config['loggers']['shell'] = {'type': 'pipe', 'filter': 'Severity >= info', 'format': '{Message}',
                                      'command': 'touch %s; cat > /dev/null' % marker}
        with admin.put('/config', json=config) as reply:
            self.assertEqual(reply.status_code, 403)
            self.assertEqual(reply.text, refused('logger "shell": the command of a pipe logger runs as the node\'s user'))
        time.sleep(2)
        self.assertFalse(os.path.exists(marker))
        self.assertNotIn('shell', admin.get_config()['loggers'])
        self.assertNotIn('[logger.shell]', read_config(a))

    @testutil.psinode_test
    def test_file_and_local_loggers_set_over_http(self, cluster):
        a = cluster.make_node()
        admin = XAdmin(a)
        logfile = os.path.join(a.dir, 'set-over-http.log')
        for (name, logger, what) in (
                ('file', {'type': 'file', 'filter': 'Severity >= info', 'format': '{Message}', 'filename': logfile},
                 'where a file logger writes (filename, target)'),
                ('sock', {'type': 'local', 'filter': 'Severity >= info', 'format': '{Message}',
                          'path': os.path.join(a.dir, 'set-over-http.sock')},
                 'the socket path of a local logger is a socket the node writes to')):
            config = admin.get_config()
            config['loggers'][name] = logger
            with admin.put('/config', json=config) as reply:
                self.assertEqual(reply.status_code, 403)
                self.assertEqual(reply.text, refused('logger "%s": %s' % (name, what)))
            self.assertNotIn(name, admin.get_config()['loggers'])
            self.assertNotIn('[logger.%s]' % name, read_config(a))
        time.sleep(1)
        self.assertFalse(os.path.exists(logfile))
        # A console logger writes to the node's own standard error and
        # nowhere else: it is taken.
        config = admin.get_config()
        config['loggers']['second'] = {'type': 'console', 'filter': 'Severity >= error', 'format': '{Message}'}
        admin.set_config(config)
        self.assertIn('second', admin.get_config()['loggers'])
        wait_for('the config file to be rewritten', lambda: '[logger.second]' in read_config(a))

    # A pipe, file or local logger that the operator set is the node's: a
    # document that repeats it as it runs is taken, and so is the document
    # exactly as GET /config gave it (the admin page sends the whole
    # document back, whatever was edited). The node gives the document out
    # without a pipe logger's command, and takes it back so: the logger
    # keeps its command. Its filter may change, and it may be removed.
    # Another command, another file or another socket is refused as for a
    # new logger.
    @testutil.psinode_test
    def test_loggers_of_the_config_file_are_repeated(self, cluster):
        a = cluster.make_node(start=False)
        marker = os.path.join(a.dir, 'pipe-logger-ran')
        # (a local logger writes datagrams to a socket that is there)
        listener = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        listener.bind(os.path.join(a.dir, 'operator.sock'))
        self.addCleanup(listener.close)
        with open(os.path.join(a.dir, 'config'), 'a') as f:
            f.write('\n[logger.shell]\ntype = pipe\nfilter = Severity >= error\nformat = {Message}\n'
                    'command = cat > /dev/null\n'
                    '\n[logger.file]\ntype = file\nfilter = Severity >= error\nformat = {Message}\n'
                    'filename = of-the-operator.log\n'
                    '\n[logger.sock]\ntype = local\nfilter = Severity >= error\nformat = {Message}\n'
                    'path = operator.sock\n')
        a.start()
        admin = XAdmin(a)
        given = admin.get_config()
        self.assertEqual({name: logger['type'] for (name, logger) in given['loggers'].items()},
                         {'stderr': 'console', 'shell': 'pipe', 'file': 'file', 'sock': 'local'})
        self.assertNotIn('command', given['loggers']['shell'])
        command = re.compile(r'\ncommand *= *cat > /dev/null\n')

        # as it was given out
        admin.set_config(given)
        self.assertEqual(admin.get_config(), given)
        # with a console logger more
        config = admin.get_config()
        config['loggers']['second'] = {'type': 'console', 'filter': 'Severity >= error', 'format': '{Message}'}
        admin.set_config(config)
        self.assertEqual(admin.get_config(), config)
        text = wait_for('the config file to be rewritten',
                        lambda: (lambda t: t if '[logger.second]' in t else None)(read_config(a)))
        self.assertRegex(text, command)
        # with other filters
        for name in ('shell', 'file', 'sock'):
            config['loggers'][name]['filter'] = 'Severity >= warning'
        admin.set_config(config)
        self.assertEqual(admin.get_config(), config)
        text = wait_for('the config file to be rewritten',
                        lambda: (lambda t: t if t.count('Severity >= warning') == 3 else None)(read_config(a)))
        self.assertRegex(text, command)

        for (name, key, value, what) in (
                ('shell', 'command', 'touch %s; cat > /dev/null' % marker,
                 'the command of a pipe logger runs as the node\'s user'),
                ('file', 'filename', os.path.join(a.dir, 'elsewhere.log'),
                 'where a file logger writes (filename, target)'),
                ('sock', 'path', os.path.join(a.dir, 'elsewhere.sock'),
                 'the socket path of a local logger is a socket the node writes to')):
            changed = admin.get_config()
            changed['loggers'][name][key] = value
            with admin.put('/config', json=changed) as reply:
                self.assertEqual(reply.status_code, 403)
                self.assertEqual(reply.text, refused('logger "%s": %s' % (name, what)))
            self.assertEqual(admin.get_config(), config)
        time.sleep(1)
        self.assertFalse(os.path.exists(marker))
        self.assertFalse(os.path.exists(os.path.join(a.dir, 'elsewhere.log')))
        self.assertRegex(read_config(a), command)

        for name in ('shell', 'file', 'sock'):
            del config['loggers'][name]
        admin.set_config(config)
        self.assertEqual(sorted(admin.get_config()['loggers']), ['second', 'stderr'])

    # The Rust node has no rule for the modules yet: it takes the document
    # and writes the list to its config file, for its next start. The test
    # records that; it does not say it is right.
    @testutil.psinode_test
    def test_pkcs11_modules_set_over_http(self, cluster):
        a = cluster.make_node()
        admin = XAdmin(a)
        config = admin.get_config()
        before = list(config['pkcs11_modules'])
        config['pkcs11_modules'] = before + [os.path.join(a.dir, 'set-over-http.so')]
        rust = 'psinode-rs' in os.path.basename(a.executable)
        with admin.put('/config', json=config) as reply:
            if rust:
                self.assertEqual(reply.status_code, 200)
            else:
                self.assertEqual(reply.status_code, 403)
                self.assertEqual(reply.text, refused('pkcs11_modules: a PKCS #11 module is a library the node loads and runs as the node\'s user'))
        if not rust:
            self.assertEqual(admin.get_config()['pkcs11_modules'], before)
            self.assertNotIn('set-over-http.so', read_config(a))

    # The modules a node was started with come back as GET /config gives
    # them, with another change in the same document as well; a list
    # without them is another list.
    @testutil.psinode_test
    def test_pkcs11_modules_of_the_operator_are_repeated(self, cluster):
        module = testutil.libsofthsm2()
        a = cluster.make_node(softhsm=module)
        admin = XAdmin(a)
        config = admin.get_config()
        self.assertEqual(config['pkcs11_modules'], [module])
        with admin.put('/config', json=config) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.get_config(), config)
        config['loggers']['second'] = {'type': 'console', 'filter': 'Severity >= warning', 'format': '{Message}'}
        with admin.put('/config', json=config) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.get_config()['pkcs11_modules'], [module])

        config['pkcs11_modules'] = []
        rust = 'psinode-rs' in os.path.basename(a.executable)
        with admin.put('/config', json=config) as reply:
            if rust:
                self.assertEqual(reply.status_code, 200)
            else:
                self.assertEqual(reply.status_code, 403)
                self.assertEqual(reply.text, refused('pkcs11_modules: a PKCS #11 module is a library the node loads and runs as the node\'s user'))
        if not rust:
            self.assertEqual(admin.get_config()['pkcs11_modules'], [module])
            self.assertIn('pkcs11-module', read_config(a))

if __name__ == '__main__':
    testutil.main()
