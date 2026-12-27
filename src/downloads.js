let records=[],firstBatch=true;
const dlButton=get('downloadsButton');
dlButton.onclick=()=>launchAt(':',dlButton);
function historyCleared(){
 get('findFile').value='';
 get('fileList').replaceChildren();
 downloadNotice('');
}
function downloadNotice(msg){get('fileNotice').textContent=msg}
function showDownloads(rows){
 if(!firstBatch&&!dlButton.classList.contains('lit')&&!document.body.classList.contains('library')&&rows.some(r=>!records.some(old=>old.id===r.id&&old.state===r.state)))dlButton.classList.add('unread');
 firstBatch=false;records=rows;
 const canClear=rows.some(r=>!['running','paused'].includes(r.state));
 document.querySelector('[data-transfer="clear"]').disabled=!canClear;
 if(!canClear)dlButton.classList.remove('unread');
 const n=rows.filter(r=>r.state==='running').length;
 dlButton.title='Загрузки · Ctrl+J'+(n?' · '+n+' в процессе':'');
 dlButton.classList.toggle('busy',!!n);
 if(document.body.classList.contains('library'))paintFiles()
}
function formatSize(n){
 const index=Math.min(3,Math.floor(Math.log(Math.max(1,n))/Math.log(1024)));
 return (n/1024**index).toLocaleString('ru',{maximumFractionDigits:1})+' '+['Б','КБ','МБ','ГБ'][index]
}
function paintFiles(){
 const list=get('fileList'),q=get('findFile').value.trim().toLowerCase();
 const shown=records.filter(r=>(r.name+' '+r.source).toLowerCase().includes(q));
 const alive=new Set(shown.map(r=>'file-'+r.id));
 for(const el of Array.from(list.children))if(!alive.has(el.id))el.remove();
 function add(el,kind,cls,text){let x=document.createElement(kind);x.className=cls;x.textContent=text;el.append(x);return x}
 if(!shown.length){add(list,'div','',q?'Ничего не найдено':'Здесь появятся скачанные файлы').id='emptyFiles';return}
 shown.forEach((r,i)=>{
 let card=get('file-'+r.id);
 if(!card){card=add(list,'div','file','');card.id='file-'+r.id}
 if(list.children[i]!==card)list.insertBefore(card,list.children[i]||null);
 if(card.dataset.state!==r.state){
 card.dataset.state=r.state;card.replaceChildren();
 add(card,'div','kind',r.name.includes('.')?r.name.split('.').pop().toUpperCase().slice(0,5):'ФАЙЛ');
 const meta=add(card,'div','meta','');add(meta,'strong','',r.name).title=r.path;
 add(meta,'small','',[r.source,new Date(r.time).toLocaleString('ru',{dateStyle:'short',timeStyle:'short'})].filter(Boolean).join('  ·  '));
 add(meta,'small','status','');
 const buttons=add(card,'div','actions','');
 function action(cmd,text){let b=add(buttons,'button','',text);b.onclick=()=>{downloadNotice('');send('transfer '+cmd+' '+r.id)}}
 if(r.state==='running'||r.state==='paused'){
 add(meta,'progress','','');
 if(r.state==='running')action('pause','Пауза');else action('resume','Продолжить');
 action('cancel','Отменить')
 }else{
 if(r.state==='done')action('reveal','Показать в папке');
 action('forget','Убрать')
 }
 }
 const status={running:r.eta||'Загрузка',paused:'Приостановлено',cancelled:'Отменено',done:'Готово',failed:'Прервано · код '+r.reason}[r.state];
 card.querySelector('.status').textContent=status+' · '+formatSize(r.bytes)+(r.total>r.bytes&&r.state!=='done'?' из '+formatSize(r.total):'');
 const progress=card.querySelector('progress');if(progress&&r.total>0){progress.max=r.total;progress.value=r.bytes}
 })
}
get('findFile').oninput=paintFiles;
document.querySelectorAll('[data-transfer]').forEach(b=>b.onclick=()=>{downloadNotice('');send('transfer '+b.dataset.transfer+' 0')});
let landingPulse;
function flyDownload(){
 if(!options.motion||reduced.matches||document.body.classList.contains('fullscreen'))return;
 const rect=dlButton.getBoundingClientRect();
 if(!rect.width||document.querySelectorAll('.file-flight').length>=4)return;
 const x=rect.left+rect.width/2,y=rect.top+rect.height/2;
 const distance=Math.min(245,x*.56);
 const file=document.createElement('span');
 file.className='file-flight';
 file.ariaHidden='true';
 file.style.cssText='position:fixed;pointer-events:none;z-index:2147483647;display:grid;place-items:center;width:30px;height:30px;border-radius:10px;background:var(--accent);color:#171821;box-shadow:0 3px 14px #0005;left:'+(x-15)+'px;top:'+(y-15)+'px';
 file.innerHTML='<svg viewBox="0 0 24 24" width="18" height="18"><path d="M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM13 3v6h6M11.5 11v6m-3-3 3 3 3-3"/></svg>';
 document.body.append(file);
 const frames=Array.from({length:25},(_,i)=>{
   const t=i/24;
   const lift=32*(1-t)-44*Math.sin(Math.PI*t);
   const scale=Math.min(1,.55+3*t,.24+3*(1-t));
   return {transform:'translate3d('+(-distance*(1-t))+'px,'+lift+'px,0) rotate('+(-22+32*t)+'deg) scale('+scale+')',opacity:Math.min(1,6*t,7*(1-t))};
 });
 const flight=file.animate(frames,{duration:580,easing:'cubic-bezier(.3,0,.4,1)'});
 flight.oncancel=()=>file.remove();
 flight.onfinish=()=>{
   file.remove();
   landingPulse?.cancel();
   landingPulse=dlButton.animate([
    {transform:'scale(1)'},{transform:'scale(1.17)',backgroundColor:'var(--accent)',color:'#171821',offset:.27},
    {transform:'scale(.96)',offset:.68},{transform:'scale(1)'}
   ],{duration:320,easing:'ease-out'});
 };
}
