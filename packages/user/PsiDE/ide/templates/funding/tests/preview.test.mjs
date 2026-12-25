import test from 'node:test';
import assert from 'node:assert/strict';
import {initial,apply} from './preview.mjs';
test("Payments debit and credit exactly the same smallest units",()=>{
 const s=initial(),n=apply(s,"donate",{id:1,amount:555});
 assert.equal(n.balances.bob,9445);assert.equal(n.balances.alice,10555);
 assert.equal(n.receipts[0].amount,555);assert.equal(n.campaigns[0].raised,s.campaigns[0].raised+555);
});
test("Invalid amounts leave balances and receipts untouched",()=>{
 const s=initial();
 for(const amount of [-1,0,.5,NaN,10001,Number.MAX_SAFE_INTEGER])assert.throws(()=>apply(s,"donate",{id:1,amount}));
 assert.deepEqual(s,initial());
});
test("Organizer alone can close, and nobody may fund a closed campaign",()=>{
 const s=initial();
 assert.throws(()=>apply(s,"close",{id:1}));
 const owner=apply(s,"switch",{name:"alice"});
 assert.throws(()=>apply(owner,"donate",{id:1,amount:1}));
 const closed=apply(owner,"close",{id:1});
 assert.throws(()=>apply(apply(closed,"switch",{name:"bob"}),"donate",{id:1,amount:5}));
});
test("Full funding closes a new campaign and rejects excess",()=>{
 const s=apply(initial(),"create",{title:"Clinic",story:"Our cause",goal:502});
 const next=apply(s,"switch",{name:"alice"});
 assert.throws(()=>apply(next,"donate",{id:4,amount:503}));
 const done=apply(next,"donate",{id:4,amount:502});
 assert.equal(done.campaigns[0].closed,true);
 assert.equal(done.balances.bob,10502);
});
