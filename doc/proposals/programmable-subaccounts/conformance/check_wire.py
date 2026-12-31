"""Compare both independent PSIO serializers with the frozen ABI examples."""
import difflib
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import json

pin = 'c9504032f069cdb49c6d6b7f6cf6a7add4a0413d'
root = Path(__file__).resolve().parent
if len(sys.argv) != 2:
    raise SystemExit("usage: python3 check_wire.py PATH_TO_PSIO")
psio = Path(sys.argv[1]).expanduser().resolve(strict=True)
if subprocess.check_output(['git','-C',str(psio),'rev-parse','HEAD'],text=True).strip() != pin:
    raise SystemExit('Use the PSIO checkout at '+pin)
expected = (root/'wire.txt').read_text()
def check(command, cwd, label):
    actual = subprocess.check_output(command,cwd=cwd,text=True)
    if actual!=expected:
        print(''.join(difflib.unified_diff(expected.splitlines(True),actual.splitlines(True),
                                           fromfile='wire.txt',tofile=label)))
        raise SystemExit(1)
    print(label+' matches all '+str(len(expected.splitlines()))+' wire vectors.')
with tempfile.TemporaryDirectory() as temp:
    tmp = Path(temp)
    cpp = tmp/'cpp'
    flags = shlex.split(os.getenv('CXXFLAGS',''))
    if Path('/opt/homebrew/include/boost').exists():
        flags += ['-I/opt/homebrew/include']
    subprocess.run([os.getenv('CXX','c++'),'-std=c++23','-I'+str(psio/'cpp/include'),
                    *flags,str(root/'wire.cpp'),'-o',str(cpp)],check=True)
    check([str(cpp)],tmp,'C++ PSIO')
    (tmp/'src').mkdir()
    (tmp/'src/main.rs').write_bytes((root/'wire.rs').read_bytes())
    (tmp/'Cargo.toml').write_text(
        '[package]\nname="psibase-wire-check"\nedition="2021"\nversion="0.1.0"\n'
        '[dependencies]\npsio={path='+json.dumps(str(psio/'rust/psio'))+'}\n')
    check(['cargo','run','--offline','--quiet'],tmp,'Rust PSIO')
