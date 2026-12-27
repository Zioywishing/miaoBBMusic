(p) => {
  const out=[];
  [31,62,125,250,500,1000,2000,4000,8000,16000].forEach((hz,i)=>{
    if (p['band'+i]) out.push('equalizer=f='+hz+':t=q:w=1.4:g='+p['band'+i]);
  });
  if(p.bassBoost)out.push('bass=f=85:t=s:w=1:g='+(p.bassBoost*.09).toFixed(4));
  if(p.stereoWidth!==100)out.push('extrastereo=m='+(p.stereoWidth/100)+':c=0');
  if(out.length && p.limiter)out.push('alimiter=limit=0.89125094:level=0:latency=1');
  return out;
}
