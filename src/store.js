const help=get('help'),link=get('storeLink'),feedback=get('feedback');
let listing='',reviewId='';
function storePage(url){
 listing='';
 try{let u=new URL(url);if(u.origin==='https://chromewebstore.google.com'&&/^\/detail\/(?:[^/]+\/)?[a-p]{32}\/?$/.test(u.pathname))listing=url}catch{}
 get('installHere').hidden=!listing
}
function openExtensions(add=false){
 send('panel show');help.showModal();managerTab(!add);if(listing)link.value=listing;
}
get('ext').onclick=()=>openExtensions(false);
help.onclose=()=>send('panel hide');
get('openStore').onclick=()=>{help.close();send('store')};
function progress(message,busy=false){
 feedback.textContent=message;
 get('fetchExt').disabled=busy;link.disabled=busy;
 get('package').hidden=true;reviewId='';
}
function downloadExtension(){
 if(!link.value.trim()){link.focus();return}
 progress('Загрузка и проверка подписи…',true);send('fetchExt '+link.value.trim())
}
get('installHere').onclick=()=>{openExtensions(true);if(!link.disabled)downloadExtension()};
get('fetchExt').onclick=downloadExtension;
link.onkeydown=e=>{if(e.key==='Enter'&&!link.disabled)downloadExtension()};
link.oninput=()=>{if(reviewId)send('cancelExt');progress('')};
get('cancelExt').onclick=()=>{send('cancelExt');progress('Установка отменена.')};
get('approveExt').onclick=()=>{if(reviewId){send('approveExt '+reviewId);progress('Установка…',true)}};
function review(info){
 progress('Подпись и ID пакета проверены.');
 get('package').hidden=false;reviewId=info.id;
 get('pkgName').textContent=info.name+' · '+info.version;
 get('pkgID').textContent=info.id;
 const extra=info.optional.flat().filter(Boolean);
 get('access').textContent=(info.permissions.join('\n')||'Нет специальных разрешений')+(extra.length?'\nДополнительно по запросу\n'+extra.join('\n'):'');
 get('approveExt').scrollIntoView({block:'nearest'});
}

/*MANAGE_JS*/
