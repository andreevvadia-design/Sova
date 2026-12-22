const shelf=(()=>{
 let kind='',rows=[],limit=60;
 const box=get('shelf'),list=get('entries'),find=get('findEntry'),clear=get('clearBox');
 function element(p,tag,cls,text){
   const el=document.createElement(tag);el.className=cls;el.textContent=text;p.append(el);return el
 }
 function paint(){
   const q=find.value.toLocaleLowerCase().trim();
   const matches=rows.filter(r=>(r.title+' '+r.url).toLocaleLowerCase().includes(q));
   get('shelfCount').textContent=matches.length+' / '+rows.length;
   get('eraseHistory').hidden=kind!=='history'||!rows.length;
   list.replaceChildren();
   if(!matches.length)element(list,'div','blank',q?'Ничего не найдено':kind==='history'?'Здесь появятся посещённые сайты':'Чтобы добавить страницу, нажмите звёздочку в адресной строке или Ctrl + D');
   for(const r of matches.slice(0,limit)){
     const line=element(list,'div','entry',''),open=element(line,'button','openEntry','');
     const info=searchInfo(r.url);
     open.title=info?.caption||r.url;open.onclick=()=>send('go '+r.url);
     let host;try{host=new URL(r.url).hostname.replace(/^www\./,'')}catch{host=''}
     element(open,'i','',info?'S':host.charAt(0).toUpperCase());
     const desc=element(open,'span','','');element(desc,'b','',libraryTitle(r,info));element(desc,'small','',info?info.mode+' Sova':r.url);
     if(kind==='history')element(line,'time','',new Date(r.time).toLocaleString('ru-RU',{dateStyle:'short',timeStyle:'short'}));
     else{
       const edit=element(line,'button','','Изменить');
       edit.onclick=()=>{
         const input=document.createElement('input');input.value=r.title;input.maxLength=240;
         open.replaceWith(input);input.focus();input.select();edit.textContent='Готово';
         edit.onclick=()=>{if(input.value.trim())send('rename '+JSON.stringify([r.url,input.value]));else paint()};
         input.onkeydown=e=>{if(e.key==='Enter')edit.click();if(e.key==='Escape')paint()}
       }
     }
     const remove=element(line,'button','','');remove.title='Удалить';remove.innerHTML=icon('x');remove.onclick=()=>send('erase '+r.url)
   }
   if(matches.length>limit)element(list,'button','','Показать ещё').onclick=()=>{limit+=60;paint()}
 }
 find.oninput=()=>{limit=60;paint()};
 get('eraseHistory').onclick=()=>clear.showModal();get('clearNo').onclick=()=>clear.close();
 get('clearYes').onclick=()=>{clear.close();send('eraseAll')};
 get('more').onclick=()=>launchAt('menu',get('more'));
 return {
  change(url,tab){
    document.body.classList.toggle('incognito',tab[5]);
    const star=get('star');star.hidden=tab[5]||!/^https?:/.test(url);
    star.setAttribute('aria-pressed',String(tab[6]));star.title=(tab[6]?'Удалить из закладок':'Добавить в закладки')+' · Ctrl+D';
    const next=url==='sova://history'?'history':url==='sova://bookmarks'?'bookmarks':'';
    if(kind===next)return;
    kind=next;rows=[];list.replaceChildren();box.hidden=!kind;
    if(!kind)return;
    find.value='';box.scrollTop=0;limit=60;
    get('shelfTitle').textContent=kind==='history'?'История':'Закладки';
    for(const b of box.querySelectorAll('[data-cmd]'))b.classList.toggle('selected',b.dataset.cmd===kind);
    send('list')
  },
  draw(type,items){if(type!==kind)return;rows=items;paint()},
  error(message='Не удалось сохранить изменения'){const notice=document.createElement('dialog');notice.textContent=message;notice.onclick=()=>notice.close();notice.onclose=()=>notice.remove();document.body.append(notice);notice.showModal();setTimeout(()=>notice.close(),4000)}
 }
})();
const tabMime='application/x-sova';
function handleDrop(e){
 const d=e.dataTransfer;
 if(!d.types.some(t=>[tabMime,'text/uri-list','text/plain'].includes(t)))return;
 if(e.target.closest('input,textarea')&&!d.types.includes(tabMime))return;
 if(e.type==='dragover'){e.preventDefault();return}
 const payload=d.getData(tabMime)||d.getData('text/plain');
 const tab=/^sova-tab:(\d+) ([a-f0-9]{32})$/.exec(payload);
 e.preventDefault();
 if(tab){send('takeTab '+tab[1]+' '+tab[2]);return}
 const link=d.getData('text/uri-list').split(/\r?\n/).find(x=>/^https?:\/\//i.test(x))||payload.trim();
 if(/^https?:\/\/[^\s]+$/i.test(link))send('dropLink '+link);
}
document.addEventListener('dragover',handleDrop);
document.addEventListener('drop',handleDrop);
function arrangeTab(el,j,row){
 el.draggable=true;el.classList.toggle('fixed',row[4]);el.classList.toggle('secret',row[5]);
 if(row[4])el.firstElementChild.textContent=row[0].slice(0,2);
 el.ondragstart=e=>{
   if(!row[7]){e.preventDefault();return}
   const value='sova-tab:'+row[7]+' '+row[8];
   el.ondragend=event=>{
     el.ondragend=null;
     if(event.dataTransfer.dropEffect==='none')send('tearOff '+row[8]);
   };
   e.dataTransfer.effectAllowed='copyMove';
   e.dataTransfer.setData(tabMime,value);
   e.dataTransfer.setData('text/plain',value);
 };
 el.ondragover=e=>{if(e.dataTransfer.types.includes('application/x-sova')){e.preventDefault();el.classList.add('drop')}};
 el.ondragleave=()=>el.classList.remove('drop');
 el.ondrop=e=>{
   el.classList.remove('drop');
   const d=e.dataTransfer;
   const value=d.getData(tabMime)||d.getData('text/plain');
   const source=Array.from(el.parentElement.children).findIndex(t=>t.dragValue===value);
   if(source<0)return;
   e.preventDefault();e.stopPropagation();send('moveTab '+source+' '+j);
 };
 el.dragValue=row[7]?'sova-tab:'+row[7]+' '+row[8]:null;
 el.oncontextmenu=e=>{e.preventDefault();send('select '+j);send('flyout '+Math.max(320,e.clientX+265)+' menu')};
}
function libraryTitle(r,info){
 if(!info)return r.title;
 if(!r.title||r.title===r.url)return info.query||info.mode+' Sova';
 return r.title.replace(/\s+[-–—]\s+(?:Поиск в Google|Google(?: Search| Поиск| Картинки| Images)?)$/i,'').replace(/^(?:Google|Google Search|Поиск в Google)$/i,'Поиск Sova')
}
function paintStars(rows){
 const list=get('starItems');list.replaceChildren();
 for(const r of rows){
   const b=document.createElement('button');const info=searchInfo(r.url);b.textContent=libraryTitle(r,info);b.title=info?.caption||r.url;b.draggable=true;b.ondragstart=e=>{e.dataTransfer.setData('text/uri-list',r.url);e.dataTransfer.setData('text/plain',r.url)};b.onclick=()=>send('go '+r.url);list.append(b)
 }
}
get('starItems').onwheel=e=>{get('starItems').scrollLeft+=e.deltaY};
