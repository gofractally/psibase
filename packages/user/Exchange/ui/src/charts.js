// The two charts' geometry: the price chart's bars and window, and the depth
// chart's window. Nothing here is a figure of a transaction.
export const CANDLE_INTERVALS = [5, 15, 60, 3600, 86400];
// The plugin's bars (`candles`: in the order of time, the four prices exact
// integers as digits with the market's `price_precision` places) as the
// chart draws them: times in milliseconds, integers as BigInt (for the
// geometry); every text of a bar (its label, its prices, its volume) is the
// plugin's.
export function bars(connection) {
  const candles = connection.edges.map(({ node }) => ({
    time: Number(node.time) * 1000, open: BigInt(node.open), high: BigInt(node.high), low: BigInt(node.low), close: BigInt(node.close),
    volume: BigInt(node.volume), complete: node.complete === true, gap: node.gap === true, label: node.label,
    openText: node.open_text, highText: node.high_text, lowText: node.low_text, closeText: node.close_text, volumeText: node.volume_text,
  })).sort((a, b) => a.time - b.time);
  return { candles, older: connection.pageInfo.hasPreviousPage ? connection.pageInfo.startCursor : null };
}
// How many candles the chart shows at each zoom level. The chart always draws
// this many slots, so a candle is the same width whatever the history holds.
// AT MOST 100 CANDLES AT ANY RESOLUTION (the owner's rule): the widest zoom
// is 100, which is also the most the service answers in one page, and the
// page holds one page of a resolution at a time.
export const MAX_CANDLES = 100;
export const CANDLE_ZOOMS = [30, 60, 100];
// The candles the chart shows: the latest `count` of a page, each in a slot of
// its own from the right edge, whatever time lies between them. `gap` marks a
// candle that does not directly follow the one before it: the plugin says so
// of each bar (`Candle.gap`); the first one shown has nothing before it.
export function chartWindow(candles, count) {
  if (!CANDLE_ZOOMS.includes(count)) throw new Error('Unsupported chart zoom.');
  const shown = candles.slice(-count);
  return shown.map((candle, index) => ({candle, slot: count - shown.length + index, gap: index > 0 && candle.gap === true}));
}
// The depth chart's window: geometry only.
export function depthBounds(currentPrice, percent) {
  percent=Number(percent);
  if(!Number.isFinite(percent)||percent<.05||percent>25)throw new Error('Choose a depth range from 0.05% to 25%.');
  return {low:currentPrice*(1-percent/100),high:currentPrice*(1+percent/100)};
}
