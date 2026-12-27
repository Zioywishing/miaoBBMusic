(p) => {
  const n = p.semitones + p.cents/100, out=[];
  if(n)out.push('rubberband=pitch='+Math.pow(2,n/12).toFixed(8)+':pitchq=quality:channels=together');
  if(p.leveling)out.push('dynaudnorm=f=60:g=5:p=0.96:m=5:r='+Math.pow(10,p.targetLufs/20).toFixed(6)+':t=0.004');
  if(out.length && p.limiter)out.push('alimiter=limit=0.89125094:level=0:latency=1');
  return out;
}
