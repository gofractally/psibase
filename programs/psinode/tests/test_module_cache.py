#!/usr/bin/python

# The directory of compiled modules that PSIBASE_NATIVE_AOT_CACHE names, which
# the nodes of a test share so that a service is compiled once and not once
# per node. What a record holds is native code that is executed as it is, so
# a node uses such a directory only if it is the user's and nobody else can
# write to it:
#
#  - one that meets this with another mode (0755, as a program that did not
#    know the rule made it) is made 0700 and used;
#  - one that others can write to is not used. The node says so once, naming
#    it, and keeps its compiled modules in its own database instead.

import os
import re
import stat
import unittest

import testutil
from predicates import *

MODULES = re.compile(r'Service modules: (\d+) compiled, (\d+) loaded from the cache')


def modules(node):
    '''(compiled, loaded) of every run of the node that has ended, oldest first'''
    with node.log() as log:
        return [(int(compiled), int(loaded)) for (compiled, loaded) in MODULES.findall(log.read())]


def mode(path):
    return stat.S_IMODE(os.stat(path).st_mode)


def directory(cluster, name, bits):
    path = os.path.join(cluster.dir, name)
    os.mkdir(path)
    os.chmod(path, bits)
    return path


class TestModuleCache(unittest.TestCase):
    @testutil.psinode_test
    def test_directory_of_another_mode_is_made_private_and_shared(self, cluster):
        shared = directory(cluster, 'modules', 0o755)
        env = {'PSIBASE_NATIVE_AOT_CACHE': shared}
        a = cluster.make_node('a', env=env)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b = cluster.make_node(env=env)
        b.connect(a)
        b.wait(new_block())
        b.shutdown()
        a.shutdown()

        self.assertEqual(mode(shared), 0o700)
        records = os.listdir(shared)
        self.assertGreater(len(records), 0, 'the nodes wrote nothing to the directory')
        for record in records:
            self.assertEqual(mode(os.path.join(shared, record)), 0o600, record)
        # a compiled, b found everything it ran compiled by a
        ((compiled, _),) = modules(a)
        self.assertGreater(compiled, 0)
        self.assertEqual(modules(b), [(0, len(records))])
        for node in (a, b):
            with node.log() as log:
                self.assertNotIn('is not used', log.read())

    @testutil.psinode_test
    def test_directory_others_can_write_is_not_used(self, cluster):
        shared = directory(cluster, 'modules', 0o777)
        a = cluster.make_node('a', env={'PSIBASE_NATIVE_AOT_CACHE': shared})
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        a.shutdown()
        a.start()
        a.wait(new_block())
        a.shutdown()

        # Not used, not repaired, and said once in each run
        self.assertEqual(os.listdir(shared), [])
        self.assertEqual(mode(shared), 0o777)
        with a.log() as log:
            said = [line for line in log if 'is not used' in line]
        self.assertEqual(len(said), 2, said)
        for line in said:
            self.assertIn('The compiled-module cache ' + shared + ' is not used', line)
            self.assertIn('mode 0777', line)
            self.assertIn('its own database', line)
        # The second run finds in the node's database what the first compiled
        (first, second) = modules(a)
        self.assertGreater(first[0], 0)
        self.assertEqual(first[1], 0)
        self.assertEqual(second[0], 0, 'the node compiled again what it had compiled')
        self.assertGreater(second[1], 0)


if __name__ == '__main__':
    testutil.main()
