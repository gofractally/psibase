. ./env-test.sh
date +%s > runs.start
for i in 1 2 3 4 5 6 7 8 9 10; do t=$(date +%s); nice $CT > run-$i.log 2>&1; echo "run $i rc=$? $(( $(date +%s) - t ))s" >> runs.txt; done
t=$(date +%s); nice $CT -- --test-threads=1 > run-serial.log 2>&1; echo "run serial rc=$? $(( $(date +%s) - t ))s" >> runs.txt
date +%s > runs.end
