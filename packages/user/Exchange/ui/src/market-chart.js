// The depth chart's window: geometry only.
export function depthBounds(currentPrice, percent) {
  percent=Number(percent);
  if(!Number.isFinite(percent)||percent<.05||percent>25)throw new Error('Choose a depth range from 0.05% to 25%.');
  return {low:currentPrice*(1-percent/100),high:currentPrice*(1+percent/100)};
}
