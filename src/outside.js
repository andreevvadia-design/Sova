(()=>{
 const close=()=>window.ipc.postMessage('sova-close-overlay');
 addEventListener('pointerdown',e=>{if(e.isTrusted)close()},true);
 addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='Escape')close()},true);
})();
(()=>{
 let dirty=false;
 addEventListener('input',e=>{if(e.isTrusted)dirty=true},true);
 addEventListener('change',e=>{if(e.isTrusted)dirty=true},true);
 addEventListener('keydown',e=>{if(e.isTrusted&&e.ctrlKey&&e.code==='KeyJ'){
 e.preventDefault();window.ipc.postMessage('sova-downloads')
 }},true);
 Object.defineProperty(window,'__sovaMaySleep',{value:()=>!dirty&&!scrollX&&!scrollY&&document.readyState==='complete'&&!document.pictureInPictureElement&&!document.querySelector('input[type=file]:valid[required]')&&
 !Array.from(document.querySelectorAll('video,audio')).some(el=>(!el.paused||el.currentTime>0)&&!el.ended)&&
 !Array.from(document.querySelectorAll('input,textarea,[contenteditable=true]')).some(el=>el.isContentEditable?el.innerText.trim():el.value!==el.defaultValue&&el.type!=='hidden')});
})()
