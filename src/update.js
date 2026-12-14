const updateBox=get('updateBox');
get('updateLater').onclick=()=>updateBox.close();
updateBox.onclose=()=>send('panel hide');
let updateCommand='checkUpdate';
get('updateCheck').onclick=get('updateNow').onclick=()=>send(updateCommand);
function updateStatus({current,version,state,message,popup}){
 const busy=state==='checking'||state==='loading',ready=state==='ready',offer=state==='offer';
 get('updateVersion').textContent='Sova '+current;
 get('updateTitle').textContent=version?'Sova '+version:'Обновления';
 get('updateInfo').textContent=offer?'Сейчас установлена Sova '+current+'. Скачать обновление внутри браузера?':message;
 get('updateStatus').textContent=offer?'Доступна Sova '+version:message;
 get('settings').classList.toggle('hasUpdate',ready||offer);
 updateCommand=offer?'fetchUpdate':ready?'restartUpdate':'checkUpdate';
 for(const b of [get('updateNow'),get('updateCheck')]){
 b.disabled=busy;
 b.textContent=offer?'Обновить':ready?'Перезапустить Sova':state==='loading'?'Скачивание…':busy?'Проверка…':'Проверить обновления'
 }
 if(popup&&options.autoUpdate&&!document.querySelector('dialog[open]')&&!document.body.classList.contains('fullscreen')){
 send('panel show');updateBox.showModal();get('updateLater').focus()
 }
}
