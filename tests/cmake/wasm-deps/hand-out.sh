#!/bin/bash
# Hands an archive out through a named pipe, and looks at the directory it is
# fetched into while it is on its way. run.cmake starts it beside the cmake
# that fetches.
#
#   hand-out.sh <pipe> <archive> <directory> <record>
#
# It waits until a file whose name starts with the archive's is in
# <directory>: cmake has opened the file it writes to, and opens the pipe
# next. It writes the names in <directory> to <record>, and only then lets
# the archive through. It gives up after 30 seconds without such a file.
set -u
pipe=$1
archive=$2
directory=$3
record=$4
name=$(basename "$archive")
for try in $(seq 1 300); do
    if ls "$directory" 2> /dev/null | grep -q "^$name"; then
        ls "$directory" > "$record"
        cat "$archive" > "$pipe"
        exit $?
    fi
    sleep 0.1
done
echo "no download of $name began in $directory" > "$record"
exit 1
