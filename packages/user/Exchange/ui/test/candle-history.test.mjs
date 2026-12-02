import {test} from 'node:test';
import assert from 'node:assert/strict';
import {bars,chartWindow,CANDLE_INTERVALS,CANDLE_ZOOMS} from '../src/candle-history.js';

const bar=(time,o,h,l,c,volume='10000',complete=true)=>({node:{time,open:o,high:h,low:l,close:c,close_text:'',volume,volume_text:'0.0001',trades:1,complete,gap:false,label:'12:00:00'},cursor:'c'+time});
test('the plugin\'s bars keep exact prices and volume, in the order of time, with the cursor of what is older',()=>{
  const page=bars({edges:[bar(7200,'90071992547409930000','90071992547409930001','1','2'),bar(3600,'5','6','4','5','9007199254740993',false)],pageInfo:{hasPreviousPage:true,startCursor:'older',hasNextPage:false,endCursor:'x'},block:9});
  assert.deepEqual(page.candles.map(c=>c.time),[3600000,7200000]);
  assert.equal(page.candles[1].high,90071992547409930001n);assert.equal(page.candles[0].volume,9007199254740993n);
  assert.equal(page.candles[0].complete,false);assert.equal(page.older,'older');
  assert.equal(bars({edges:[],pageInfo:{hasPreviousPage:false,startCursor:''},block:1}).older,null);
});
test('the chart shows a fixed number of candles, one slot each, and marks missing time',()=>{
  assert.deepEqual(CANDLE_INTERVALS,[5,15,60,3600,86400]);
  const candles=[0,5000,20000,25000].map(time=>({time}));
  const shown=chartWindow(candles,CANDLE_ZOOMS[0],5);
  assert.deepEqual(shown.map(s=>s.slot),[26,27,28,29]);
  assert.deepEqual(shown.map(s=>s.gap),[false,false,true,false]);
  assert.throws(()=>chartWindow(candles,7,5),/zoom/);
});
