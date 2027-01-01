#!/usr/bin/env python3
"""The option of cmake/ServiceForms.cmake, tried on a made-up project.

A project with no language includes the tree's list and prints what it read:
no compiler runs and nothing is built. Every configure is in a temporary
folder that the test removes again.

What is held: the defaults (written out below: a change of a default, or of
which other forms are refused or not built, changes this file too); that a form
which can be chosen is taken, and the configure then says so in one line, as
long as the folder holds it; that a refused form, a C++ form the list says is
not built, a value that is neither form and an option for a service the list
does not have each stop the configure and say the service, the value and the
reason; that a target declared for a C++ form that is not built stops it too,
and every other C++ form is given its place in the build
(psibase_service_form_cpp_place); that an entry which cannot be is no entry;
that
tools/build-time/check-service-forms.py reads the list as CMake does; and that
a package is given the module and the schema of the form the build packs, and
the Rust form of a service is declared only where it is that form
(psibase_service_form_module, with a made-up cargo_psibase_service that says
what it was asked to declare).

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

# The form of each service that a build packs when nothing else is said, the
# services whose other form is refused, and those whose C++ form is not built:
# its source is kept in the tree and no target compiles it.
RUST = ('Accounts', 'AuthDelegate', 'AuthSig', 'Producers', 'SetCode', 'Transact', 'VerifyBls',
        'VerifyK1', 'VerifyR1')
CPP = ('AuthAny', 'AuthNone', 'CpuLimit', 'Db')
REFUSED = ('Accounts', 'AuthDelegate', 'SetCode', 'Transact', 'VerifyR1')
NOT_BUILT = ('AuthSig', 'Producers')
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
message(STATUS "not-built=${PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT}")
if(EXTRA)
    psibase_service_form(X ${EXTRA})
    message(STATUS "entry X=${PSIBASE_FORM_DEFAULT_X}")
endif()
if(WITH_PLACES)
    foreach(name IN LISTS PSIBASE_SERVICE_FORMS ITEMS Other)
        if(NOT name IN_LIST PSIBASE_SERVICE_FORMS_CPP_NOT_BUILT OR name STREQUAL "${PLACE_OF}")
            psibase_service_form_cpp_place(${name} place)
            message(STATUS "place ${name}=${place}")
        endif()
    endforeach()
endif()
if(WITH_MODULES)
    function(cargo_psibase_service target)
        cmake_parse_arguments(PARSE_ARGV 1 ARG "" "MANIFEST;CRATE;WASM;SCHEMA;UI_EVENTS" "")
        message(STATUS "declared ${target}=${ARG_MANIFEST}|${ARG_CRATE}")
        set(${ARG_WASM} made/${ARG_CRATE}.wasm PARENT_SCOPE)
        set(${ARG_SCHEMA} made/${ARG_CRATE}.schema.json PARENT_SCOPE)
        if(ARG_UI_EVENTS)
            set(${ARG_UI_EVENTS} made/${ARG_CRATE}.ui-events.json PARENT_SCOPE)
        endif()
    endfunction()
    foreach(name IN LISTS PSIBASE_SERVICE_FORMS)
        set(events)
        if(name STREQUAL "${UI_EVENTS_OF}")
            set(events UI_EVENTS ui_events)
        endif()
        psibase_service_form_module(${name} WASM wasm SCHEMA schema TARGET target ${events})
        message(STATUS "module ${name}=${wasm}|${schema}|${target}|${ui_events}")
    endforeach()
endif()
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
                                                             'node-tests=', 'not-built=')))}
        # (with -DWITH_PLACES=ON) where the target of each C++ form stands in the build
        self.places = dict(line[len('place '):].split('=', 1) for line in said
                           if line.startswith('place '))
        self.extra = [line for line in said if line.startswith('entry X=')]
        self.not_default = [line[len(NOT_DEFAULT):] for line in said
                            if line.startswith(NOT_DEFAULT)]
        # (with -DWITH_MODULES=ON) what each package was given: the module, the schema, the
        # target and the document of UI events; and what the made-up cargo_psibase_service
        # was asked to declare: the manifest and the crate, by target
        self.modules = {name: value.split('|') for name, value in (
            line[len('module '):].split('=', 1) for line in said if line.startswith('module '))}
        self.declared = [line[len('declared '):] for line in said if line.startswith('declared ')]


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

    def stopped(self, start, end, *options, build='build', read=False):
        """A configure that is to stop, and to say why in ONE line that begins and ends as
        given (the service, the value and the reason are not spread over lines). read:
        the stop is one after the list was read."""
        done = self.configure(*options, build=build)
        self.assertNotEqual(done.code, 0, done.text)
        if not read:
            self.assertEqual(done.forms, {}, 'nothing is read after the stop')
        said = [line for line in done.lines if line.startswith(start) and line.endswith(end)]
        self.assertEqual(len(said), 1, done.text)
        return done

    def reasons(self, key):
        """Why the list refuses a form, or says a C++ form is not built: by service, as
        tools/build-time/check-service-forms.py reads it."""
        with open(LIST, encoding='utf-8') as file:
            return {entry['name']: entry[key] for entry in the_check().read_list(file.read())[0]}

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
        self.assertEqual(sorted(done.lists['not-built']), sorted(NOT_BUILT))
        self.assertEqual(done.not_default, [], 'nothing is said of forms at the defaults')

    def test_the_check_reads_the_list_as_cmake_does(self):
        with open(LIST, encoding='utf-8') as file:
            services, wrong = the_check().read_list(file.read())
        self.assertEqual(wrong, [])
        self.assertEqual({entry['name']: entry['default'] for entry in services},
                         self.chosen().forms)
        self.assertEqual(sorted(entry['name'] for entry in services if entry['refused']),
                         sorted(REFUSED))
        self.assertEqual(sorted(entry['name'] for entry in services if entry['not_built']),
                         sorted(NOT_BUILT))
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
        for at, name in enumerate(sorted(set(RUST + CPP) - set(REFUSED) - set(NOT_BUILT))):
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
        reasons = self.reasons('refused')
        for at, name in enumerate(REFUSED):
            form = other('rust' if name in RUST else 'cpp')
            self.assertGreater(len(reasons[name]), 20, name)
            self.stopped(f"PSIBASE_FORM_{name} is '{form}': that form of {name} is refused: "
                         + reasons[name], '(cmake/ServiceForms.cmake)',
                         f'-DPSIBASE_FORM_{name}={form}', build=f'build-{at}')

    def test_a_refused_form_stops_a_folder_that_was_configured_before(self):
        self.chosen()
        self.stopped("PSIBASE_FORM_SetCode is 'cpp': that form of SetCode is refused: ",
                     '(cmake/ServiceForms.cmake)', '-DPSIBASE_FORM_SetCode=cpp')

    def test_a_cpp_form_that_is_not_built_stops_the_configure_with_its_reason(self):
        reasons = self.reasons('not_built')
        for at, name in enumerate(NOT_BUILT):
            self.assertIn(name, RUST)
            self.assertGreater(len(reasons[name]), 20, name)
            self.stopped(f"PSIBASE_FORM_{name} is 'cpp': the C++ form of {name} is not in the "
                         'build, its source is kept and no target compiles it: '
                         + reasons[name], '(cmake/ServiceForms.cmake)',
                         f'-DPSIBASE_FORM_{name}=cpp', build=f'build-{at}')
        self.chosen(build='build-before')
        self.stopped("PSIBASE_FORM_Producers is 'cpp': the C++ form of Producers is not in the "
                     'build', '(cmake/ServiceForms.cmake)', '-DPSIBASE_FORM_Producers=cpp',
                     build='build-before')

    def test_the_target_of_every_cpp_form_is_given_its_place(self):
        built = sorted(set(RUST) - set(NOT_BUILT))
        places = self.chosen('-DWITH_PLACES=ON').places
        self.assertEqual(places, {**{name: 'tests' for name in built},
                                  **{name: 'packed' for name in CPP}, 'Other': 'packed'},
                         'a C++ form that is not built has no place and is not asked for')
        chosen = self.chosen('-DWITH_PLACES=ON', '-DPSIBASE_FORM_VerifyK1=cpp',
                             '-DPSIBASE_FORM_Db=rust', build='build-chosen').places
        self.assertEqual((chosen['VerifyK1'], chosen['Db']), ('packed', 'tests'))
        self.assertEqual({name: place for name, place in chosen.items()
                          if name not in ('VerifyK1', 'Db')},
                         {name: place for name, place in places.items()
                          if name not in ('VerifyK1', 'Db')})
        # The node program written in C++: the modules its tests read stay in the default
        # build, but one the build packs is packed.
        node = self.chosen('-DWITH_PLACES=ON', '-DPSIBASE_BUILD_CPP_NODE=ON',
                           build='build-node').places
        self.assertEqual({name for name, place in node.items() if place == 'node-tests'},
                         set(CPP_NODE_TESTS))
        self.assertEqual({name: place for name, place in node.items()
                          if name not in CPP_NODE_TESTS},
                         {name: place for name, place in places.items()
                          if name not in CPP_NODE_TESTS})
        both = self.chosen('-DWITH_PLACES=ON', '-DPSIBASE_BUILD_CPP_NODE=ON',
                           '-DPSIBASE_FORM_VerifyK1=cpp', build='build-both').places
        self.assertEqual((both['VerifyK1'], both['VerifyR1']), ('packed', 'node-tests'))

    def test_a_target_of_a_cpp_form_that_is_not_built_stops_the_configure(self):
        reasons = self.reasons('not_built')
        for at, name in enumerate(NOT_BUILT):
            for node in ('OFF', 'ON'):
                done = self.stopped(
                    f'{name}: a target of its C++ form is declared, and the list says that '
                    'form is not in the build (CPP_NOT_BUILT, cmake/ServiceForms.cmake): '
                    + reasons[name], '', '-DWITH_PLACES=ON', f'-DPLACE_OF={name}',
                    f'-DPSIBASE_BUILD_CPP_NODE={node}', build=f'build-{at}-{node}', read=True)
                self.assertNotIn(name, done.places)

    def test_an_entry_that_cannot_be_is_no_entry(self):
        whole = 'DEFAULT;rust;CRATE;x-svc;PACKAGE;X'
        self.assertEqual(self.chosen('-DEXTRA=' + whole).extra, ['entry X=rust'])
        self.assertEqual(self.chosen('-DEXTRA=' + whole + ';CPP_NOT_BUILT;why not',
                                     build='build-not').extra, ['entry X=rust'])
        usage = 'psibase_service_form(X): DEFAULT <rust|cpp> CRATE <crate> PACKAGE <package>'
        both = 'CPP_NOT_BUILT is for a service packed in its Rust'
        for at, (more, said) in enumerate((
                (';REFUSED', usage), (';CPP_NOT_BUILT', usage), (';CPP_NOT_BUILT; ', usage),
                (';REFUSED;one;CPP_NOT_BUILT;two', both),
                (';CPP_NOT_BUILT;why;CPP_NODE_TESTS', both), (';more', usage))):
            done = self.configure('-DEXTRA=' + whole + more, build=f'build-{at}')
            self.assertNotEqual(done.code, 0, more + '\n' + done.text)
            self.assertIn(said, ' '.join(done.text.split()), more)
            self.assertEqual(done.extra, [], more)
        done = self.configure('-DEXTRA=DEFAULT;cpp;CRATE;x-svc;PACKAGE;X;CPP_NOT_BUILT;why',
                              build='build-cpp')
        self.assertNotEqual(done.code, 0, done.text)
        self.assertIn(both, ' '.join(done.text.split()))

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

    def given(self, *options, build='build'):
        """What every package is given and what was declared, held to the forms of that
        configure: (the configure, the crate of each service)."""
        with open(LIST, encoding='utf-8') as file:
            crates = {entry['name']: entry['crate']
                      for entry in the_check().read_list(file.read())[0]}
        done = self.chosen('-DWITH_MODULES=ON', *options, build=build)
        top = os.path.realpath(os.path.join(self.folder.name, build))
        self.assertEqual(sorted(done.modules), sorted(RUST + CPP))
        declared = []
        for name, (wasm, schema, target, _) in done.modules.items():
            if done.forms[name] == 'cpp':
                self.assertEqual((os.path.realpath(wasm), os.path.realpath(schema), target),
                                 (os.path.join(top, name + '.wasm'),
                                  os.path.join(top, name + '-schema.json'), ''), name)
            else:
                crate = crates[name]
                self.assertEqual((wasm, schema, target),
                                 (f'made/{crate}.wasm', f'made/{crate}.schema.json',
                                  name + 'Rust'), name)
                declared.append(f'{name}Rust=packages/system/{name}/service-rs/Cargo.toml|{crate}')
        self.assertEqual(sorted(done.declared), sorted(declared),
                         'the Rust form is declared where the build packs it, once, and '
                         'nowhere else')
        return done, crates

    def test_a_package_is_given_the_module_of_the_form_the_build_packs(self):
        done, _ = self.given()
        self.assertEqual(len(done.declared), len(RUST))

    def test_a_chosen_cpp_form_is_given_and_its_rust_form_is_not_declared(self):
        done, _ = self.given('-DPSIBASE_FORM_VerifyK1=cpp')
        self.assertEqual(done.modules['VerifyK1'][2], '')
        self.assertEqual([line for line in done.declared if 'VerifyK1' in line], [])
        self.assertEqual(len(done.declared), len(RUST) - 1)

    def test_a_chosen_rust_form_is_declared_and_given(self):
        done, crates = self.given('-DPSIBASE_FORM_Db=rust')
        self.assertEqual(done.modules['Db'][:3],
                         [f"made/{crates['Db']}.wasm", f"made/{crates['Db']}.schema.json",
                          'DbRust'])
        self.assertEqual(len(done.declared), len(RUST) + 1)

    def test_the_document_of_ui_events_is_the_rust_forms(self):
        done, crates = self.given('-DUI_EVENTS_OF=Producers')
        self.assertEqual(done.modules['Producers'][3],
                         f"made/{crates['Producers']}.ui-events.json")
        asked = self.configure('-DWITH_MODULES=ON', '-DUI_EVENTS_OF=Db', build='build-cpp')
        self.assertNotEqual(asked.code, 0, asked.text)
        self.assertIn('Db: its package carries a document of UI events', asked.text)
        self.assertNotIn('module Db=', asked.text)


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
