#!/usr/bin/env python3
"""The tests of tools/build-time/set-members.py, on made-up packages.

Every package is written here, into a temporary folder that the test removes
again, and the tool is run on it as a person runs it: no build is needed.

    python3 -I tools/build-time/test/test_set_members.py
"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, '..', 'set-members.py')

# sha256 of b'abc' and of no bytes, written out: the test does not ask the
# code it tests what a hash is.
ABC = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
NOTHING = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'

# The set every case starts from. A member is (name, bytes).
SET = {
    'Alpha': [('meta.json', b'{"name":"Alpha"}'),
              ('service/alpha.wasm', b'\0asm' + bytes(range(200)))],
    'Beta': [('meta.json', b'{"name":"Beta"}'), ('data/site/index.html', b'<p>beta</p>' * 40),
             ('service/beta.wasm', b'\0asm' + bytes(range(100, 250)))],
}


def write_set(folder, packages, date=(2020, 1, 1, 0, 0, 0), method=zipfile.ZIP_DEFLATED,
              backwards=False):
    """Write {package: [(member, bytes)]} as `<package>.psi` zip archives into a new folder."""
    os.mkdir(folder)
    for package, members in packages.items():
        with zipfile.ZipFile(os.path.join(folder, package + '.psi'), 'w') as archive:
            for name, content in (reversed(members) if backwards else members):
                info = zipfile.ZipInfo(name, date_time=date)
                archive.writestr(info, content, compress_type=method)
    return folder


def run_tool(folder, *options):
    """(exit code, standard output as text, standard error as text) of the tool on a folder."""
    done = subprocess.run([sys.executable, '-I', TOOL, *options, folder], capture_output=True,
                          timeout=120)
    return done.returncode, done.stdout.decode('utf-8'), done.stderr.decode('utf-8')


def changed(packages, package, member, content):
    """The set with one member of one package given other bytes (None: the member is taken out)."""
    out = {name: list(members) for name, members in packages.items()}
    kept = [(name, old) for name, old in out[package] if name != member]
    if content is not None:
        kept.append((member, content))
    out[package] = kept
    return out


class SetMembers(unittest.TestCase):
    def setUp(self):
        self.top = tempfile.mkdtemp(prefix='set-members-test-')
        self.addCleanup(shutil.rmtree, self.top)

    def lines(self, name, packages, **how):
        """The tool's lines for a set written into a folder of its own."""
        code, out, err = run_tool(write_set(os.path.join(self.top, name), packages, **how))
        self.assertEqual((code, err), (0, ''))
        self.assertTrue(out.endswith('\n'))
        return out.splitlines()

    def test_a_line_is_package_member_bytes_hash(self):
        got = self.lines('one', {'Pkg': [('b/two words.txt', b''), ('a.txt', b'abc')]})
        self.assertEqual(got, [f'Pkg/a.txt 3 {ABC}', f'Pkg/b/two words.txt 0 {NOTHING}'])

    def test_the_same_set_twice_gives_the_same_output(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        first, second = run_tool(folder), run_tool(folder)
        self.assertEqual(first[0], 0)
        self.assertEqual(first, second)
        self.assertEqual(len(first[1].splitlines()), 5)

    def test_the_same_members_written_another_way_give_the_same_output(self):
        # Another order of members, another date, stored and not deflated: the archives' own
        # bytes differ, what they unpack to does not.
        plain = self.lines('plain', SET)
        other = self.lines('other', SET, date=(2031, 12, 31, 23, 59, 58),
                           method=zipfile.ZIP_STORED, backwards=True)
        with open(os.path.join(self.top, 'plain', 'Beta.psi'), 'rb') as one:
            with open(os.path.join(self.top, 'other', 'Beta.psi'), 'rb') as two:
                self.assertNotEqual(one.read(), two.read())
        self.assertEqual(plain, other)

    def test_one_byte_changed_in_one_member_changes_exactly_that_line(self):
        member, content = SET['Beta'][2]
        other = bytearray(content)
        other[-1] ^= 1  # the last byte, and the length stays
        before = self.lines('before', SET)
        after = self.lines('after', changed(SET, 'Beta', member, bytes(other)))
        gone, new = sorted(set(before) - set(after)), sorted(set(after) - set(before))
        self.assertEqual((len(gone), len(new), len(before), len(after)), (1, 1, 5, 5))
        head = f'Beta/{member} {len(content)} '
        self.assertTrue(gone[0].startswith(head) and new[0].startswith(head), (gone, new))

    def test_a_member_added_shows(self):
        before = self.lines('before', SET)
        after = self.lines('after', changed(SET, 'Alpha', 'service/alpha-schema.json', b'abc'))
        new = sorted(set(after) - set(before))
        self.assertEqual(new, [f'Alpha/service/alpha-schema.json 3 {ABC}'])
        self.assertEqual(set(before) - set(after), set())

    def test_a_member_removed_shows(self):
        before = self.lines('before', SET)
        after = self.lines('after', changed(SET, 'Beta', 'service/beta.wasm', None))
        gone = sorted(set(before) - set(after))
        self.assertEqual(len(gone), 1)
        self.assertTrue(gone[0].startswith('Beta/service/beta.wasm 154 '), gone)
        self.assertEqual(set(after) - set(before), set())

    def test_a_package_removed_shows(self):
        before = self.lines('before', SET)
        after = self.lines('after', {'Alpha': SET['Alpha']})
        self.assertEqual(after, [line for line in before if line.startswith('Alpha/')])
        self.assertEqual(len(before) - len(after), 3)

    def test_a_folder_with_no_package_is_refused(self):
        # Two empty answers would compare equal: no answer is given.
        folder = os.path.join(self.top, 'empty')
        os.mkdir(folder)
        with open(os.path.join(folder, 'index.json'), 'w') as index:
            index.write('[]')
        code, out, err = run_tool(folder)
        self.assertEqual((code, out), (2, ''))
        self.assertIn('no .psi file here', err)
        code, out, err = run_tool(os.path.join(self.top, 'absent'))
        self.assertEqual((code, out), (2, ''))

    def test_a_package_that_is_no_archive_is_refused(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        with open(os.path.join(folder, 'Gamma.psi'), 'wb') as broken:
            broken.write(b'not a zip archive')
        code, out, err = run_tool(folder)
        self.assertEqual((code, out), (2, ''))
        self.assertIn('Gamma.psi', err)

    def test_exactly_the_packages_named_gives_the_lines(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        plain = run_tool(folder)
        self.assertEqual(run_tool(folder, '--exactly', 'Beta,Alpha'), plain)
        self.assertEqual((plain[0], len(plain[1].splitlines())), (0, 5))

    def test_a_package_more_than_those_named_is_a_finding(self):
        # (a target that is to build one package, and built the others too)
        folder = write_set(os.path.join(self.top, 'set'), SET)
        code, out, err = run_tool(folder, '--exactly', 'Alpha')
        self.assertEqual((code, out), (1, ''))
        self.assertIn('holds 2 packages and is to hold exactly 1 (Alpha); more: Beta', err)
        self.assertNotIn('missing', err)

    def test_a_package_named_and_not_there_is_a_finding(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        code, out, err = run_tool(folder, '--exactly', 'Alpha,Beta,Gamma')
        self.assertEqual((code, out), (1, ''))
        self.assertIn('is to hold exactly 3 (Alpha Beta Gamma); missing: Gamma', err)
        self.assertNotIn('more', err)

    def test_a_name_is_the_whole_name_of_a_package(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        code, out, err = run_tool(folder, '--exactly', 'Alph,Beta')
        self.assertEqual((code, out), (1, ''))
        self.assertIn('more: Alpha; missing: Alph', err)

    def test_exactly_with_no_name_is_refused(self):
        folder = write_set(os.path.join(self.top, 'set'), SET)
        code, out, err = run_tool(folder, '--exactly', ',')
        self.assertEqual((code, out), (2, ''))
        code, out, err = run_tool('--exactly', folder)
        self.assertEqual((code, out), (2, ''))


if __name__ == '__main__':
    sys.dont_write_bytecode = True
    unittest.main(verbosity=2)
