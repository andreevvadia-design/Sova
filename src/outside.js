(()=>{
 const close=()=>window.ipc.postMessage('sova-close-overlay');
 addEventListener('pointerdown',e=>{if(e.isTrusted)close()},true);
 addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='Escape')close()},true);
})()
