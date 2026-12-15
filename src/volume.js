(()=>{
 if(window.__sovaVolume)return;
 let level=100,ctx,gain,observer;
 const sources=new WeakSet(),before=new WeakMap();
 function adjust(media){
  if(!before.has(media))before.set(media,media.volume);
  if(level>100&&!sources.has(media)){
   const src=media.currentSrc||media.src;
   if(!src||media.srcObject)return;
   if(new URL(src,location.href).origin!==location.origin&&!media.crossOrigin)return;
   try{
    if(!ctx){ctx=new AudioContext();gain=ctx.createGain();gain.connect(ctx.destination)}
    ctx.createMediaElementSource(media).connect(gain);sources.add(media);gain.gain.value=level/100;
   }catch{return}
  }
  media.volume=level===100?before.get(media):Math.min(1,level/100);
  if(level===100)before.delete(media)
 }
 function scan(){document.querySelectorAll('audio,video').forEach(adjust)}
 function resume(){if(ctx?.state==='suspended')ctx.resume().catch(()=>{})}
 function playing(e){if(e.target instanceof HTMLMediaElement&&level!==100)adjust(e.target);resume()}
 window.__sovaVolume=n=>{
  level=n;scan();
  if(gain)gain.gain.value=Math.max(1,n/100);
  resume();
  if(!observer){
   observer=new MutationObserver(records=>{for(const r of records)for(const el of r.addedNodes)if(el.nodeType===1){
    if(el.matches('audio,video'))adjust(el);else el.querySelectorAll('audio,video').forEach(adjust)
   }});
   document.addEventListener('playing',playing,true);document.addEventListener('loadedmetadata',playing,true);document.addEventListener('pointerdown',resume,true)
  }
  if(n===100)observer.disconnect();else observer.observe(document,{subtree:true,childList:true});
  return [...document.querySelectorAll('video,audio')].some(m=>sources.has(m))?'boost':document.querySelector('video,audio')?'media':'empty'
 };
})();
