#!/usr/bin/env python3
"""The option of cmake/ServiceForms.cmake, tried on a made-up project.

A project with no language includes the tree's list and prints what it read:
no compiler runs and nothing is built. Every configure is in a temporary
folder that the test removes again.

What is held: the defaults (written out below: a change of a default, or of
which other forms are refused, changes this file too); that a form which can be
chosen is taken, and the configure then says so in one line, as long as the
folder holds it; that a refused form, a value that is neither form and an
option for a service the list does not have each stop the configure and say
the service, the value and the reason; and that
tools/build-time/check-service-forms.py reads the list as CMake does.

    python3 -I tools/build-time/test/test_service_forms.py
        [--cmake CMAKE] [--generator GENERATOR]
"""
import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TREE = os.path.normpath(os.path.join(HERE, '..', '..', '..'))
LIST = os.path.join(TREE, 'cmake', 'ServiceForms.cmake')
CMAKE = 'cmake'
GENERATOR = None

# The form of each service that a build packs when nothing else is said, and
# the services whose other form is refused.
RUST = ('AuthSig', 'Producers', 'SetCode', 'VerifyBls', 'VerifyK1', 'VerifyR1')
CPP = ('Accounts', 'AuthAny', 'AuthDelegate', 'AuthNone', 'CpuLimit', 'Db', 'Transact')
REFUSED = ('AuthSig', 'Producers', 'SetCode', 'VerifyR1')
# The services whose C++ module the tests of the node program written in C++ read.
CPP_NODE_TESTS = ('VerifyK1', 'VerifyR1')
NOT_DEFAULT = 'service forms that are not the default: '

PROJECT = '''cmake_minimum_required(VERSION 3.16.3)
project(service_forms_test NONE)
if(AS_WASM)
    set(IS_WASM YES)
endif()
include("${LIST}")
foreach(name IN LISTS PSIBASE_SERVICE_FORMS)
    message(STATUS "form ${name}=${PSIBASE_FORM_${name}}")
endforeach()
message(STATUS "cpp=${PSIBASE_CPP_FORM_SERVICES}")
message(STATUS "rust=${PSIBASE_RUST_FORM_SERVICES}")
message(STATUS "args=${PSIBASE_SERVICE_FORM_ARGS}")
message(STATUS "node-tests=${PSIBASE_SERVICE_FORMS_CPP_NODE_TESTS}")
'''


def the_check():
    """tools/build-time/check-service-forms.py, loaded by its path."""
    path = os.path.join(HERE, '..', 'check-service-forms.py')
    spec = importlib.util.spec_from_file_location('check_service_forms', path)
    module = importlib.util.module_from_spec(spec)
    # (nothing is written beside it: a test leaves the tree as it was)
    kept, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = kept
    return module


def other(form):
    return 'cpp' if form == 'rust' else 'rust'


class Configured:
    """What one configure of the made-up project said."""

    def __init__(self, done):
        self.code = done.returncode
        self.text = done.stdout + done.stderr
        self.lines = [line.strip() for line in self.text.splitlines()]
        said = [line[3:] for line in done.stdout.splitlines() if line.startswith('-- ')]
        self.forms = dict(line[len('form '):].split('=', 1) for line in said
                          if line.startswith('form '))
        self.lists = {key: [word for word in value.split(';') if word]
                      for key, value in (line.split('=', 1) for line in said
                                         if line.startswith(('cpp=', 'rust=', 'args=',
                                                             'node-tests=')))}
        self.not_default = [line[len(NOT_DEFAULT):] for line in said
                            if line.startswith(NOT_DEFAULT)]


class ServiceForms(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.project = os.path.join(self.folder.name, 'project')
        os.mkdir(self.project)
        with open(os.path.join(self.project, 'CMakeLists.txt'), 'w', encoding='utf-8') as file:
            file.write(PROJECT)

    def configure(self, *options, build='build'):
        command = [CMAKE, '-S', self.project, '-B', os.path.join(self.folder.name, build),
                   '-DLIST=' + LIST]
        if GENERATOR:
            command += ['-G', GENERATOR]
        return Configured(subprocess.run(command + list(options), capture_output=True, text=True,
                                         timeout=120))

    def chosen(self, *options, build='build'):
        """A configure that is to end well."""
        done = self.configure(*options, build=build)
        self.assertEqual(done.code, 0, done.text)
        return done

    def stopped(self, start, end, *options, build='build'):
        """A configure that is to stop, and to say why in ONE line that begins and ends as
        given (the service, the value and the reason are not spread over lines)."""
        done = self.configure(*options, build=build)
        self.assertNotEqual(done.code, 0, done.text)
        self.assertEqual(done.forms, {}, 'nothing is read after the stop')
        said = [line for line in done.lines if line.startswith(start) and line.endswith(end)]
        self.assertEqual(len(said), 1, done.text)

    def test_the_defaults(self):
        done = self.chosen()
        self.assertEqual(done.forms, {**{name: 'rust' for name in RUST},
                                      **{name: 'cpp' for name in CPP}})
        self.assertEqual(sorted(done.lists['rust']), sorted(RUST))
        self.assertEqual(sorted(done.lists['cpp']), sorted(CPP))
        self.assertEqual(sorted(done.lists['args']),
                         sorted(f'-DPSIBASE_FORM_{name}={form}'
                                for name, form in done.forms.items()))
        self.assertEqual(sorted(done.lists['node-tests']), sorted(CPP_NODE_TESTS))
        self.assertEqual(done.not_default, [], 'nothing is said of forms at the defaults')

    def test_the_check_reads_the_list_as_cmake_does(self):
        with open(LIST, encoding='utf-8') as file:
            services, wrong = the_check().read_list(file.read())
        self.assertEqual(wrong, [])
        self.assertEqual({entry['name']: entry['default'] for entry in services},
                         self.chosen().forms)
        self.assertEqual(sorted(entry['name'] for entry in services if entry['refused']),
                         sorted(REFUSED))
        self.assertEqual(sorted(entry['name'] for entry in services if entry['cpp_node_tests']),
                         sorted(CPP_NODE_TESTS))
        for entry in services:
            self.assertTrue(os.path.isfile(os.path.join(
                TREE, 'packages', 'system', entry['name'], 'src', entry['name'] + '.cpp')),
                f"{entry['name']}: the source of the C++ form")
            with open(os.path.join(TREE, 'packages', 'system', entry['name'], 'service-rs',
                                   'Cargo.toml'), encoding='utf-8') as manifest:
                self.assertIn(f"name = \"{entry['crate']}\"", manifest.read(),
                              f"{entry['name']}: the crate of the Rust form")

    def test_every_form_that_can_be_chosen_is_taken_and_said(self):
        for at, name in enumerate(sorted(set(RUST + CPP) - set(REFUSED))):
            form = other('rust' if name in RUST else 'cpp')
            done = self.chosen(f'-DPSIBASE_FORM_{name}={form}', build=f'build-{at}')
            self.assertEqual(done.forms[name], form)
            self.assertIn(name, done.lists[form])
            self.assertNotIn(name, done.lists[other(form)])
            self.assertIn(f'-DPSIBASE_FORM_{name}={form}', done.lists['args'])
            self.assertEqual(len(done.not_default), 1, done.text)
            self.assertTrue(done.not_default[0].startswith(f'{name}={form} ('), done.text)
            self.assertEqual(sum(value != ('rust' if key in RUST else 'cpp')
                                 for key, value in done.forms.items()), 1)

    def test_several_are_said_in_one_line(self):
        done = self.chosen('-DPSIBASE_FORM_VerifyK1=cpp', '-DPSIBASE_FORM_Db=rust')
        self.assertEqual(len(done.not_default), 1, done.text)
        self.assertTrue(done.not_default[0].startswith('Db=rust VerifyK1=cpp ('), done.text)

    def test_a_folder_keeps_its_value_and_says_so_every_time(self):
        self.chosen('-DPSIBASE_FORM_VerifyK1=cpp')
        again = self.chosen()
        self.assertEqual(again.forms['VerifyK1'], 'cpp')
        self.assertEqual(len(again.not_default), 1, again.text)
        back = self.chosen('-DPSIBASE_FORM_VerifyK1=rust')
        self.assertEqual(back.forms['VerifyK1'], 'rust')
        self.assertEqual(back.not_default, [])

    def test_the_wasm_project_takes_the_values_and_does_not_say_them_again(self):
        done = self.chosen('-DAS_WASM=ON', '-DPSIBASE_FORM_VerifyK1=cpp')
        self.assertEqual(done.forms['VerifyK1'], 'cpp')
        self.assertEqual(done.not_default, [])

    def test_every_refused_form_stops_the_configure_with_its_reason(self):
        with open(LIST, encoding='utf-8') as file:
            reasons = {entry['name']: entry['refused']
                       for entry in the_check().read_list(file.read())[0]}
        for at, name in enumerate(REFUSED):
            form = other('rust' if name in RUST else 'cpp')
            self.assertGreater(len(reasons[name]), 20, name)
            self.stopped(f"PSIBASE_FORM_{name} is '{form}': that form of {name} is refused: "
                         + reasons[name], '(cmake/ServiceForms.cmake)',
                         f'-DPSIBASE_FORM_{name}={form}', build=f'build-{at}')

    def test_a_refused_form_stops_a_folder_that_was_configured_before(self):
        self.chosen()
        self.stopped("PSIBASE_FORM_Producers is 'cpp': that form of Producers is refused: ",
                     '(cmake/ServiceForms.cmake)', '-DPSIBASE_FORM_Producers=cpp')

    def test_a_value_that_is_neither_form_stops_the_configure(self):
        for at, value in enumerate(('c++', 'Rust', 'both', '', 'ON', 'rust;cpp')):
            self.stopped(f"PSIBASE_FORM_Db is '{value}': the form of Db is rust or cpp "
                         '(the default is cpp; ', 'cmake/ServiceForms.cmake)',
                         f'-DPSIBASE_FORM_Db={value}', build=f'build-{at}')

    def test_an_option_for_a_service_the_list_does_not_have_stops_the_configure(self):
        for at, name in enumerate(('VerifyBr1', 'verifyk1', 'RTransact')):
            self.stopped(f"PSIBASE_FORM_{name} is 'rust': {name} is no service with two forms "
                         '(cmake/ServiceForms.cmake lists them: Accounts AuthAny ', ' VerifyR1)',
                         f'-DPSIBASE_FORM_{name}=rust', build=f'build-{at}')


if __name__ == '__main__':
    arguments = sys.argv[1:]
    for option in ('--cmake', '--generator'):
        if option in arguments[:-1]:
            at = arguments.index(option)
            value = arguments[at + 1]
            del arguments[at:at + 2]
            if option == '--cmake':
                CMAKE = value
            else:
                GENERATOR = value
    unittest.main(argv=sys.argv[:1] + arguments)
