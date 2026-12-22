const prefs=get('prefs'),palette=['#b9afff','#80d7ff','#80dfbe','#ffb69a','#f2a8d0'];
let options={};
function configure(values){
 const restyle=options.searchStyle!==values.searchStyle;
 options=values;
 if(restyle&&previous&&document.activeElement!==get('bar'))showAddress(previous);
 document.body.classList.toggle("showStars",!!values.bookmarkBar);
 document.documentElement.style.setProperty('--accent',palette[values.color]);
 for(const [index,el] of [...get('palette').children].entries())el.setAttribute('aria-pressed',index===values.color);
 for(const el of prefs.querySelectorAll('input'))el.checked=values[el.id];
 for(const [cls,key] of Object.entries({noMotion:'motion',noTiles:'tiles',noStatus:'statusLine',noOwl:'owl3d'}))document.body.classList.toggle(cls,!values[key]);
 if(!values.motion||!values.owl3d)document.querySelectorAll('#mascot b').forEach(el=>el.getAnimations().forEach(a=>a.cancel()));
}
function changePref(key,value){send('pref '+JSON.stringify({[key]:value}))}
palette.forEach((color,i)=>{
 const b=document.createElement('button');b.title=['Лавандовый','Голубой','Мятный','Персиковый','Розовый'][i];b.style.setProperty('--swatch',color);b.onclick=()=>changePref('color',i);get('palette').append(b)
});
prefs.onchange=e=>changePref(e.target.id,e.target.checked);
get('settings').onclick=()=>{send('panel show');prefs.showModal()};
prefs.onclose=()=>send('panel hide');
prefs.onclick=e=>{if(e.target===prefs){let r=prefs.getBoundingClientRect();if(e.clientX<r.left||e.clientY<r.top||e.clientX>r.right||e.clientY>r.bottom)prefs.close()}};
get('resetPrefs').onclick=()=>send('pref reset');
document.addEventListener('keydown',e=>{
 if(e.ctrlKey&&e.code==='Comma'){e.preventDefault();if(prefs.open)prefs.close();else if(!document.querySelector('dialog[open]'))get('settings').click()}
},true);
