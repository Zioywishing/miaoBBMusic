(p) => {
  const out = p.gain === 1 ? [] : ['volume='+p.gain];
  if(out.length && p.limiter)out.push('alimiter=limit=0.89125094:level=0:latency=1');
  return out;
}
