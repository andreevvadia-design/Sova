const pinned=document.createElement('div');
pinned.id='pinned';get('ext').before(pinned);
function toolbar(data){
 pinned.replaceChildren();
 for(let item of data.items.filter(row=>row.pinned&&((row.enabled&&row.launch)||row.preview))){
 const b=document.createElement('button');b.title=item.name;b.setAttribute('aria-label',item.name);b.dataset.folder=item.folder;
 if(item.icon){const img=new Image(18,18);img.src=item.icon;b.append(img)}else b.textContent=item.name[0];
 b.onclick=()=>launchAt(item.folder,b);pinned.append(b)
 }
}
function anchor(b){return Math.round(b.getBoundingClientRect().right)}
function toolFolder(key){return key.replace(/^(options|side|launch):/,'')}
function launchAt(folder,source){
 const b=source||[...pinned.children].find(el=>el.dataset.folder===toolFolder(folder))||get('ext');
 send('flyout '+anchor(b)+' '+folder)
}
function quickManage(folder,add){
 openExtensions(add);
 if(!add&&folder)window.jumpTo=folder;
}
get('ext').onclick=()=>send('quick '+anchor(get('ext')));
function markTools(folder){folder=toolFolder(folder);get('more').classList.toggle('lit',folder==='menu');
 const button=get('downloadsButton');
 button.classList.toggle('lit',folder===':');
 button.setAttribute('aria-expanded',folder===':');
 if(folder===':')button.classList.remove('unread');
 get('ext').classList.toggle('lit',folder==='*');
 for(const button of pinned.children)button.classList.toggle('lit',button.dataset.folder===folder)
}

document.addEventListener('pointerdown',e=>{
 if(!e.target.closest('#pinned,#ext,#downloadsButton,#more')&&document.querySelector('nav .lit'))send('outside')
},true);
document.addEventListener('keydown',e=>{if(e.key==='Escape')send('outside')},true);
