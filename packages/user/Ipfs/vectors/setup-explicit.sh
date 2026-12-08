#!/bin/sh
# Sets every Import option of the profile unixfs-v1-2025 (IPIP-0499) in a
# kubo repository, one by one (and not through `ipfs config profile apply`):
#
#   setup-explicit.sh <the ipfs binary> <the repository (IPFS_PATH)>
#
# The repository is one made for this (`ipfs init --empty-repo`), never ~/.ipfs.
set -eu
IPFS_PATH="$2"
export IPFS_PATH
"$1" config --json Import.CidVersion 1
"$1" config Import.HashFunction sha2-256
"$1" config --json Import.UnixFSRawLeaves true
"$1" config Import.UnixFSChunker size-1048576
"$1" config Import.UnixFSDAGLayout balanced
"$1" config --json Import.UnixFSFileMaxLinks 1024
"$1" config --json Import.UnixFSDirectoryMaxLinks 0
"$1" config --json Import.UnixFSHAMTDirectoryMaxFanout 256
"$1" config Import.UnixFSHAMTDirectorySizeEstimation block
"$1" config Import.UnixFSHAMTDirectorySizeThreshold 256KiB
"$1" config Import.UnixFSPBNodeFieldOrder links-first
