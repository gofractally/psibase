#!/usr/bin/env python3
"""x-ipfs gives a file the id the IPFS tools give it (gofractally/psibase#2433).

    xipfs-check.py [--quick]

For every input of vectors.json and deep.json (whose ids two IPFS
implementations computed: generate.mjs, generate-deep.mjs), the id that
x-ipfs's uploader (packages/local/XIpfs/tools/upload.py) computes is the
same. Nothing is uploaded and no node is needed: the inputs are made in
memory, a part at a time.

Also: the ids that x-ipfs's own test (packages/local/XIpfs/test/XIpfs-test.cpp)
states for these inputs are in the two files, so that test and this one
are about the same vectors.

--quick leaves out the inputs of deep.json that are not zeros (they take
most of a minute: 4096 different parts each).

The vectors are those of the IPFS profile unixfs-v1-2025 (1,024 links a
node): until x-ipfs's uploader builds that width, the inputs of more than
174 parts are DIFFERENT here.
Exit 0: all the same.
"""
import json
import os
import re
import sys

here = os.path.dirname(os.path.abspath(__file__))
xipfs = os.path.join(here, '..', '..', '..', 'local', 'XIpfs')
sys.path.insert(0, os.path.join(xipfs, 'tools'))
import upload  # noqa: E402

quick = '--quick' in sys.argv[1:]
failed = 0
cases = [('pattern', v) for v in json.load(open(os.path.join(here, 'vectors.json')))['vectors']]
cases += [(v['fill'], v) for v in json.load(open(os.path.join(here, 'deep.json')))['vectors']]
known = set()
for fill, v in cases:
    known.add(v['cid'])
    if quick and fill == 'pattern' and v['chunks'] > 4096:
        print('skipped  %s:%d' % (fill, v['size']))
        continue
    source = upload.Input('%s:%d' % (fill, v['size']))
    ours = upload.cid_text(upload.tree(source)[0])
    same = ours == v['cid'] and source.parts == v['chunks']
    print('%s  %s:%d (%d parts) %s' % ('same     ' if same else 'DIFFERENT', fill, v['size'], source.parts,
                                         '' if same else 'x-ipfs %s, the IPFS tools %s' % (ours, v['cid'])))
    failed += not same

text = open(os.path.join(xipfs, 'test', 'XIpfs-test.cpp')).read()
# (the section of that test about files in a tree: "a file of more than <the width> parts")
section = re.search(r'a file of more than [0-9][0-9,]* parts', text)
stated = re.findall(r'cidToString\(cid\) == "(b[a-z2-7]+)"', text[section.start():]) if section else []
# An id that is in no vector file must be the uploader's own id of the
# least file of three levels (zeros, 1024 x 1024 + 1 parts: 1 TiB + 1 MiB),
# which no tool has been run on: there the test and the uploader agree by
# construction only. When deep.json has that case the id is known above.
LEAST_DEEP = 'zeros:%d' % ((upload.LINKS * upload.LINKS + 1) * upload.PART)
built = None
unknown = [cid for cid in stated if cid not in known]
if unknown:
    built = upload.cid_text(upload.tree(upload.Input(LEAST_DEEP))[0])
ok = len(stated) >= 2 and len(unknown) <= 1 and all(cid == built for cid in unknown)
print('%s  the %d ids XIpfs-test.cpp states for files in a tree are in the vectors%s'
      % ('same     ' if ok else 'DIFFERENT', len(stated),
         '' if not unknown else ' (but one: of %s, the uploader\'s id, checked by no tool)' % LEAST_DEEP))
failed += not ok
sys.exit(1 if failed else 0)
