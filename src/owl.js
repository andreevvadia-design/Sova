function owl(){
const canvas=document.querySelector('canvas'),g=canvas.getContext('webgl',{alpha:true,antialias:true,premultipliedAlpha:false});
if(!g)return;
const p=g.createProgram();
function shader(type,src){let s=g.createShader(type);g.shaderSource(s,src);g.compileShader(s);if(!g.getShaderParameter(s,g.COMPILE_STATUS))throw Error(g.getShaderInfoLog(s));g.attachShader(p,s)}
shader(g.VERTEX_SHADER,`attribute vec3 pos,norm,col;uniform vec2 turn; uniform vec3 dance;varying vec3 N,C;
vec3 rotate(vec3 q){float a=turn.x,b=turn.y; q.xz=mat2(cos(a),-sin(a),sin(a),cos(a))*q.xz;q.yz=mat2(cos(b),-sin(b),sin(b),cos(b))*q.yz;return q;}
void main(){N=rotate(norm);C=col;vec3 q=rotate(pos);
float side=dance.z;
if(side!=0.){
 float a=side*(dance.y*side*.87-.14);
 mat2 spin=mat2(cos(a),sin(a),-sin(a),cos(a));
 q=pos*dance.x;q.xy=spin*q.xy+vec2(side*.74,-.26);N=norm;N.xy=spin*N.xy;
}else{float a=dance.y*.11;q.xy=mat2(cos(a),sin(a),-sin(a),cos(a))*q.xy;q.y+=.05*abs(dance.y);}
gl_Position=vec4(q.xy*vec2(.455,.91),-q.z*.55,1.);}`);
shader(g.FRAGMENT_SHADER,`precision mediump float;varying vec3 N,C;
void main(){vec3 n=normalize(N),l=normalize(vec3(-.55,.85,.8));float d=.69+.31*dot(n,l);float rim=pow(1.-max(0.,n.z),3.);
float spec=pow(max(0.,dot(n,normalize(l+vec3(0,0,1)))),32.);gl_FragColor=vec4(C*d+vec3(.17,.15,.27)*rim+.13*spec,1.);}`);
g.linkProgram(p);g.useProgram(p);let vertices=new Float32Array(14*17*33*9),indices=new Uint16Array(14*16*32*6),vi=0,ii=0;
function shape(x,y,z,a,b,c,color,taper=0,lean=0){
function point(i,j){let u=i*Math.PI/16,v=j*Math.PI/16,h=Math.cos(u),r=Math.sin(u),X=r*Math.cos(v),Z=r*Math.sin(v),k=1-taper*h;
return [x+a*X*k+lean*h,y+b*h,z+c*Z*k,X/a,(h*k+taper*r*r-X*lean/a)/b,Z/c,...color]}
for(let i=0;i<=16;i++)for(let j=0;j<=32;j++){let a=vi/9;vertices.set(point(i,j),vi);vi+=9;if(i<16&&j<32){indices.set([a,a+33,a+1,a+33,a+34,a+1],ii);ii+=6}}}
const violet=[.69,.64,1],white=[1.09,1.08,1.18];
shape(0,-.06,0,.93,.86,.68,violet);
for(const s of [-1,1]){
shape(s*.665,.55,-.035,.225,.36,.24,violet,.86,s*.2);
shape(s*.39,.035,.48,.445,.46,.235,white);
shape(s*.39,.04,.63,.329,.349,.19,[.115,.102,.20]);
shape(s*.39-.09,.158,.806,.075,.075,.024,[1.5,1.5,1.5]);
shape(s*.39+.095,-.075,.81,.031,.031,.014,[.82,.78,1.1])}
shape(0,-.325,.705,.118,.151,.12,[1.25,.81,.38],-.72);

const head=ii;
for(const side of [-1,1])shape(.36*side,0,.23,.53,.205,.20,[.69,.64,1],0,0);
const wing=(ii-head)/2,dance=g.getUniformLocation(p,'dance');
let start=-2000;
g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ARRAY_BUFFER,vertices,g.STATIC_DRAW);g.bindBuffer(g.ELEMENT_ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ELEMENT_ARRAY_BUFFER,indices,g.STATIC_DRAW);indices=null;
['pos','norm','col'].forEach((name,i)=>{let a=g.getAttribLocation(p,name);g.enableVertexAttribArray(a);g.vertexAttribPointer(a,3,g.FLOAT,false,36,i*12)});
g.enable(g.DEPTH_TEST);let loc=g.getUniformLocation(p,'turn'),size=ii;vertices=null;
let x=0,y=0,tx=0,ty=0,frame=0,last=0;
function paint(t){let k=1-Math.exp(-Math.min(32,t-last)/95);last=t;x+=k*(tx-x);y+=k*(ty-y);
g.clear(g.COLOR_BUFFER_BIT|g.DEPTH_BUFFER_BIT);g.uniform2f(loc,x,y);
const progress=Math.max(0,(t-start)/1800),playing=progress<1;
const fade=Math.max(0,Math.min(1,progress*8,(1-progress)*8)),beat=fade*Math.sin(progress*6*Math.PI);
g.uniform3f(dance,fade,beat,0);g.drawElements(g.TRIANGLES,head,g.UNSIGNED_SHORT,0);
if(playing)for(let j=0;j<2;j++){g.uniform3f(dance,fade,beat,j*2-1);g.drawElements(g.TRIANGLES,wing,g.UNSIGNED_SHORT,2*(head+wing*j))}

frame=playing||Math.abs(x-tx)+Math.abs(y-ty)>.0008?requestAnimationFrame(paint):0}
canvas.parentNode.dance=()=>{start=performance.now();if(!frame)frame=requestAnimationFrame(paint)};paint(0);canvas.style.opacity=1;canvas.parentNode.style.background='none';
function aim(a,b){tx=a;ty=b;if(!frame)frame=requestAnimationFrame(paint)}
const track=e=>{if(!document.body.matches('.site')&&!matchMedia('(prefers-reduced-motion: reduce)').matches)aim((e.clientX/innerWidth-.5)*.48,(.43-e.clientY/innerHeight)*.36)};
document.addEventListener('pointermove',track);
document.documentElement.onpointerleave=()=>aim(0,0);
canvas.parentNode.release3d=()=>{
 const parent=canvas.parentNode;
 if(frame)cancelAnimationFrame(frame);
 document.removeEventListener('pointermove',track);
 document.documentElement.onpointerleave=null;
 parent.dance=null;parent.release3d=null;
 g.getExtension('WEBGL_lose_context')?.loseContext();
 const fresh=canvas.cloneNode(false);fresh.style.opacity=0;canvas.replaceWith(fresh);
 parent.style.background='';loaded=false;
}
}


