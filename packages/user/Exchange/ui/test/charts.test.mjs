import {test} from 'node:test';
import assert from 'node:assert/strict';
import {bars,chartWindow,CANDLE_INTERVALS,CANDLE_ZOOMS,MAX_CANDLES} from '../src/charts.js';

const bar=(time,o,h,l,c,volume='10000',complete=true)=>({node:{time,open:o,high:h,low:l,close:c,open_text:'O',high_text:'H',low_text:'L',close_text:'C',volume,volume_text:'0.0001',trades:1,complete,gap:time===7200,label:'12:00:00'},cursor:'c'+time});
test('the plugin\'s bars keep exact prices and volume, in the order of time, with the cursor of what is older',()=>{
  const page=bars({edges:[bar(7200,'90071992547409930000','90071992547409930001','1','2'),bar(3600,'5','6','4','5','9007199254740993',false)],pageInfo:{hasPreviousPage:true,startCursor:'older',hasNextPage:false,endCursor:'x'},block:9});
  assert.deepEqual(page.candles.map(c=>c.time),[3600000,7200000]);
  assert.equal(page.candles[1].high,90071992547409930001n);assert.equal(page.candles[0].volume,9007199254740993n);
  assert.equal(page.candles[0].complete,false);assert.equal(page.older,'older');
  // every text of a bar is the plugin's: its label, its four prices, its volume
  assert.deepEqual([page.candles[1].label,page.candles[1].openText,page.candles[1].highText,page.candles[1].lowText,page.candles[1].closeText,page.candles[1].volumeText,page.candles[1].gap],['12:00:00','O','H','L','C','0.0001',true]);
  assert.equal(bars({edges:[],pageInfo:{hasPreviousPage:false,startCursor:''},block:1}).older,null);
});
test('the chart shows a fixed number of candles, one slot each, and marks missing time',()=>{
  assert.deepEqual(CANDLE_INTERVALS,[5,15,60,3600,86400]);
  // Whether time is missing before a bar is the plugin's to say (`Candle.gap`).
  const candles=[[0,true],[5000,false],[20000,true],[25000,false]].map(([time,gap])=>({time,gap}));
  const shown=chartWindow(candles,CANDLE_ZOOMS[0]);
  assert.deepEqual(shown.map(s=>s.slot),[26,27,28,29]);
  assert.deepEqual(shown.map(s=>s.gap),[false,false,true,false]);
  assert.throws(()=>chartWindow(candles,7),/zoom/);
});

test('a chart is at most 100 candles at any resolution: no zoom shows more, and the page asks for one zoom\'s worth and keeps no more',async()=>{
  assert.equal(MAX_CANDLES,100);
  assert.ok(CANDLE_ZOOMS.every(n=>n<=MAX_CANDLES)&&Math.max(...CANDLE_ZOOMS)===MAX_CANDLES,JSON.stringify(CANDLE_ZOOMS));
  const many=Array.from({length:500},(_,i)=>({time:i*5000,gap:false}));
  assert.equal(chartWindow(many,CANDLE_ZOOMS.at(-1)).length,MAX_CANDLES);
  assert.throws(()=>chartWindow(many,200),/zoom/);
  const {readFile}=await import('node:fs/promises');
  const app=await readFile(new URL('../src/app.js',import.meta.url),'utf8');
  // One page of the zoom's size is asked for, and it REPLACES what was held (older bars are another page, not more bars).
  assert.ok(app.includes("page: last(state.candleCount, before)"));
  assert.ok(app.includes("state.candles.set(name, { candles: page.candles, older: page.older, before, revision, error: null })"));
});
