import calendar
from datetime import datetime, timedelta, timezone
import requests

def _get_producer_name(prod):
    if isinstance(prod, str):
        return prod
    else:
        return prod.producer

def producers_are(expected):
    expected = [_get_producer_name(p) for p in expected]
    print("waiting for producers: %s" % expected)
    expected.sort()
    def result(node):
        (prods, nextProds) = node.get_producers()
        print("producers: %s, next producers %s" % (prods, nextProds))
        prods.sort()
        return len(nextProds) == 0 and prods == expected
    return result

def new_block():
    now = datetime.now(timezone.utc)
    print("waiting for block produced after %s" % now.isoformat())
    def result(node):
        try:
            header = node.get_block_header()
            if header is None:
                return False
            timestamp = header['time']
        except requests.exceptions.HTTPError:
            return False
        print(timestamp)
        if timestamp.endswith('Z'):
            timestamp = timestamp[:-1] + '+00:00'
        return datetime.fromisoformat(timestamp) + timedelta(seconds=1) > now
    return result

def no_new_blocks():
    print('waiting for block production to stop')
    def result(node):
        now = datetime.now(timezone.utc)
        header = node.get_block_header()
        timestamp = header['time']
        print(timestamp)
        if timestamp.endswith('Z'):
            timestamp = timestamp[:-1] + '+00:00'
        return datetime.fromisoformat(timestamp) + timedelta(seconds=2) < now
    return result

def irreversible(num):
    print("waiting for block %s to be committed" % num)
    def result(node):
        commitNum = node.get_block_header()['commitNum']
        print("commitNum: %d" % commitNum)
        return commitNum >= num
    return result

def block_after(num):
    '''
    True once the head block's number is above num: a block was made after
    num was read.

    For a wait, or a "no block", that follows a stop and a start of the
    node. new_block() judges the head block by its date against the clock,
    and a node that is told to stop finishes the block it has open: when
    the node is up again, the last block of the run before can be less
    than a second old and is taken for a new one. A number that was read
    after the start is not met by a block of the run before.
    '''
    print("waiting for a block after %s" % num)
    def result(node):
        try:
            header = node.get_block_header()
            if header is None:
                return False
            blockNum = header['blockNum']
        except requests.exceptions.HTTPError:
            return False
        print("blockNum: %d" % blockNum)
        return blockNum > num
    return result
