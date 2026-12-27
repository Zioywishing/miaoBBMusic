(p) => {
  const c=p.compression/100,out=[];
  if(c){
    const db=-10-18*c, ratio=1+4.5*c, makeup=Math.min(10,-db*(1-1/ratio)*.42);
    out.push('acompressor=threshold='+Math.pow(10,db/20)+':ratio='+ratio+':attack=8:release=180:knee=2:makeup='+Math.pow(10,makeup/20));
  }
  if(p.crossfeed)out.push('crossfeed=strength='+p.crossfeed/100+':level_in=1');
  if(p.vocalClarity)out.push('equalizer=f=3000:t=q:w=0.9:g='+p.vocalClarity*.06);
  if(out.length && p.limiter)out.push('alimiter=limit=0.89125094:level=0:latency=1');
  return out;
}
