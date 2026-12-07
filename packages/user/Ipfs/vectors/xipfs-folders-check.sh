#!/bin/bash
# Reads each folder block of folders.json (the bytes kubo stores, which are the bytes this
# service hashes: core's tests hold them equal) with x-ipfs's OWN parser
# (packages/local/XIpfs/include/services/local/IpfsFormat.hpp: parseDagPb, parseUnixFs), as
# x-ipfs does when a directory is put and when a path is walked, and prints what it finds.
# x-ipfs stores a node's bytes as they are, under the hash of those bytes: so the same folder
# has the same id there if its parser takes these bytes as a directory with these entries.
#   xipfs-folders-check.sh <scratch dir>
here="$(cd "$(dirname "$0")" && pwd)"; scratch="$1"
mkdir -p "$scratch/stub/psibase"
cat > "$scratch/stub/psibase/crypto.hpp" <<'H'
#pragma once
#include <array>
#include <cstdint>
namespace psibase { using Checksum256 = std::array<std::uint8_t, 32>; }
H
cat > "$scratch/check.cpp" <<'C'
#include <services/local/IpfsFormat.hpp>
#include <cstdio>
#include <cstdlib>
using namespace LocalService::ipfs;
int main(int argc, char** argv)
{
   std::string hex = argv[1];
   std::vector<unsigned char> bytes;
   for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
      bytes.push_back(static_cast<unsigned char>(std::strtoul(hex.substr(i, 2).c_str(), nullptr, 16)));
   auto node = parseDagPb(bytes);
   auto fs   = node ? parseUnixFs(node->data) : std::nullopt;
   if (!fs || fs->type != UnixFsType::directory) { std::puts("NOT A DIRECTORY"); return 1; }
   std::printf("directory, %zu entries, %zu bytes:", node->links.size(), bytes.size());
   for (const auto& link : node->links)
      std::printf(" %s(%s,%llu)", link.name.c_str(), link.cid.codec == codecRaw ? "raw" : "dag-pb", (unsigned long long)link.size);
   std::puts("");
}
C
c++ -std=c++20 -I "$scratch/stub" -I "$here/../../../local/XIpfs/include" -o "$scratch/check" "$scratch/check.cpp" || exit 1
python3 - "$here" "$scratch" <<'PY'
import json, subprocess, sys
here, scratch = sys.argv[1:]
for case in json.load(open(f'{here}/folders.json'))['folders']:
    if 'block' in case:
        print(case['name'], '->', subprocess.run([f'{scratch}/check', case['block']], capture_output=True, text=True).stdout.strip())
PY
