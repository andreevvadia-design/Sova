(()=>{
 if(window!==top||location.protocol!=='chrome-extension:')return;
 addEventListener('load',()=>{
 const body=document.body;
 if(!body)return;
 let last='';
 function measure(){
 const rect=body.getBoundingClientRect(),css=getComputedStyle(body);
 const w=Math.ceil(Math.max(body.scrollWidth,rect.width)+parseFloat(css.marginLeft)+parseFloat(css.marginRight));
 const h=Math.ceil(Math.max(body.scrollHeight,rect.height)+parseFloat(css.marginTop)+parseFloat(css.marginBottom));
 const size=w+' '+h;
 if(w>0&&h>0&&size!==last){last=size;window.ipc.postMessage('size '+size)}
 }
 new ResizeObserver(measure).observe(body);
 measure()
 },{once:true})
})()
