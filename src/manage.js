function managerTab(manage){
 get('manageView').hidden=!manage;
 get('addView').hidden=manage;
 get('installedTab').setAttribute('aria-selected',manage);
 get('addTab').setAttribute('aria-selected',!manage);
 if(manage)send('listExt');
}
get('installedTab').onclick=()=>managerTab(true);
get('addTab').onclick=()=>managerTab(false);
function showInstalled(items,message){
 const list=get('manageList');
 list.replaceChildren();
 get('extensionsNote').textContent=message;
 get('installedTab').textContent='Установлено · '+items.length;
 function make(parent,tag,cls,text){
 const el=document.createElement(tag);el.className=cls;el.textContent=text;parent.append(el);return el
 }
 if(!items.length){
 make(list,'p','','Здесь появятся установленные расширения.');
 make(list,'button','primary','Добавить расширение').onclick=()=>managerTab(false);
 }
 for(const item of items){
 const card=make(list,'div','addon',''),row=make(card,'div','row','');
 make(row,'span','badge',item.name.slice(0,1).toUpperCase());
 if(item.icon){const im=new Image(24,24);im.src=item.icon;row.firstChild.replaceChildren(im)}
 if(window.jumpTo===item.folder){window.jumpTo=null;requestAnimationFrame(()=>card.scrollIntoView({block:'nearest'}))}
 const copy=make(row,'div','copy','');
 make(copy,'strong','',item.name);
 const ready=typeof item.enabled==='boolean';
 make(copy,'small',item.enabled?'live':'',item.version+' · '+(ready?(item.enabled?'Включено':'Выключено'):(item.error||'Требуется перезапуск')));
 const toggle=make(row,'button','toggleExt','');
 toggle.title=(item.enabled?'Выключить ':'Включить ')+item.name;
 toggle.setAttribute('aria-label',toggle.title);toggle.setAttribute('role','switch');toggle.setAttribute('aria-checked',!!item.enabled);toggle.disabled=!ready;
 toggle.onclick=()=>{toggle.disabled=true;send((item.enabled?'disableExt ':'enableExt ')+item.folder)};
 const buttons=make(card,'div','row actions','');
 buttons.style.flexWrap='wrap';
 function page(label,prefix='',style=''){
   const b=make(buttons,'button',style,label);
   b.disabled=!item.enabled;
   b.title=item.enabled?label+' · '+item.name:'Включите расширение';
   b.onclick=()=>{help.close();setTimeout(()=>launchAt(prefix+item.folder),35)};
 }
 if(item.launch){
   if(item.folder==='jghecgabfgfdldnmbfkhmffcabddioke'){
     page('Громкость Sova','','primary');
     page('Панель расширения','launch:');
   }else if(item.launch===item.side)page('Боковая панель','side:','primary');
   else if(item.launch===item.options)page('Настройки','options:','primary');
   else page('Открыть','','primary');
   if(item.options&&item.options!==item.launch)page('Настройки','options:');
   if(item.side&&item.side!==item.launch&&item.side!==item.options)page('Боковая панель','side:');
 }else make(buttons,'small','','Без панели');
 const detail=make(buttons,'button','','Подробнее');
 const del=make(buttons,'button','danger','Удалить');
 const info=make(card,'div','fine','');info.hidden=true;
 make(info,'p','fine','ID · '+(item.id||item.folder)+'\n\nРазрешения и сайты\n'+(item.permissions.join('\n')||'Нет')+'\n\nДополнительные разрешения\n'+(item.optional.flat().filter(Boolean).join('\n')||'Нет'));
 detail.onclick=()=>{info.hidden=!info.hidden;detail.textContent=info.hidden?'Подробнее':'Свернуть'};
 const confirm=make(card,'div','','');confirm.hidden=true;
 make(confirm,'p','','Удалить «'+item.name+'» из Sova? Папка расширения будет перенесена в RemovedExtensions.');
 const choices=make(confirm,'div','row','');
 const cancel=make(choices,'button','','Отмена'),approve=make(choices,'button','danger','Да, удалить');
 del.onclick=()=>{confirm.hidden=false;buttons.hidden=true;info.hidden=true;toggle.disabled=true;cancel.focus()};
 cancel.onclick=()=>{confirm.hidden=true;buttons.hidden=false;toggle.disabled=!ready;detail.textContent='Подробнее'};
 approve.onclick=()=>{approve.disabled=true;send('removeExt '+item.folder)};
 }
}
