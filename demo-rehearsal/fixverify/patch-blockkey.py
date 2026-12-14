p = "run-demo-fix.sh"
t = open(p).read()


def sub(a, b):
    global t
    assert t.count(a) == 1, a
    t = t.replace(a, b)


sub(
    'PROD_KEY=${PROD_KEY:-$KEYDIR/prod.key}              # block signing and prod\'s transactions',
    'PROD_KEY=${PROD_KEY:-$KEYDIR/prod.key}              # the ACCOUNT prod\'s key: prod\'s transactions\n'
    'BLOCK_KEY=${BLOCK_KEY:-$KEYDIR/block.key}           # the producer\'s BLOCK-SIGNING key (the node holds it; it signs for the producers: root, the services\' accounts). Another key than PROD_KEY, as tools/page-load/boot-chain.sh has it since 5d785c2b97.',
)
sub(
    'TEMPLATE="$TREE/share/psibase/config.in" KEYFILE="$PROD_KEY" OUT',
    'TEMPLATE="$TREE/share/psibase/config.in" KEYFILE="$BLOCK_KEY" OUT',
)
sub(
    '    chmod 600 "$ENROLL_PW" "$PROD_KEY"',
    '    [ -s "$BLOCK_KEY" ] || "$CLI" key generate -o "$BLOCK_KEY" > /dev/null\n'
    '    chmod 600 "$ENROLL_PW" "$PROD_KEY" "$BLOCK_KEY"',
)
sub('-k "$PROD_KEY" --block-key "$PROD_KEY"', '-k "$PROD_KEY" --block-key "$BLOCK_KEY"')
sub(
    '--proxy "unix:$DB/socket" --sign "$PROD_KEY" \\\n        > "$LOGS/open-signup.log"',
    '--proxy "unix:$DB/socket" --sign "$PROD_KEY" --sign "$BLOCK_KEY" \\\n        > "$LOGS/open-signup.log"',
)
open(p, "w").write(t)
print("patched")
