(p) => {
  if(!p.wet)return [];
  const mix=p.wet*Math.PI/200, decay=(.16+2.5*p.roomSize*p.roomSize).toFixed(4);
  const cut=(16000-14200*p.damping).toFixed(1);
  const out = ['aresample=48000,aformat=channel_layouts=stereo,asplit[d][x];'+
    'anoisesrc=r=48000:d='+decay+':seed=1589[l];anoisesrc=r=48000:d='+decay+':seed=5023[r];'+
    '[l][r]join=inputs=2:channel_layout=stereo,lowpass=f='+cut+',afade=t=out:d='+decay+
    ':curve=exp,adelay='+p.preDelayMs+':all=1[ir];[x][ir]afir=gtype=gn:minp=512:maxp=4096,extrastereo=m='+p.width/100+
    ":c=0[w];[d][w]amix=inputs=2:duration=first:weights='"+Math.cos(mix).toFixed(6)+' '+(Math.sin(mix)*.5).toFixed(6)+"':normalize=0"];
  if(out.length && p.limiter)out.push('alimiter=limit=0.89125094:level=0:latency=1');
  return out;
}
