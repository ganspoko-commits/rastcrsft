// Call in a dedicated local test project after implementing the module route.
export async function diagnose(report=console.log){
 const results=[];
 const put=(name,ok,info='')=>{results.push({name,ok,info});report(results.at(-1))};
 const canvas=document.createElement('canvas');
 put('WebGL 2',!!canvas.getContext('webgl2'));
 put('WebAssembly',typeof WebAssembly==='object');
 for(const id of ['terrain','graphics','actors','physics','navigation']){
  try{
   const lib=await import('/__modules/'+id+'/1.0.0/index.js');
   if(id==='terrain'){
    const mesh=lib.surfaceNets([33,33,33],(x,y,z)=>Math.max(Math.hypot(x-16,y-16,z-16)-12.3,3.7-Math.hypot(x-16,y-16)));
    if(mesh.cells.length!==6800)throw Error('geometry mismatch');
   }
   if(id==='graphics'){
    const r=new lib.WebGLRenderer({canvas}),s=new lib.Scene(),cam=new lib.PerspectiveCamera(60,1,.1,10);
    const g=new lib.BoxGeometry(),m=new lib.MeshNormalMaterial();new lib.MeshBVH(g);
    s.add(new lib.Mesh(g,m));cam.position.z=3;r.setSize(128,128);r.render(s,cam);
    const px=new Uint8Array(4),gl=r.getContext();
    gl.readPixels(64,64,1,1,gl.RGBA,gl.UNSIGNED_BYTE,px);
    m.dispose();g.dispose();r.dispose();if(!px[2])throw Error('empty frame');
   }
   if(id==='actors'){lib.ecs.addEntity(lib.ecs.createWorld());new lib.ai.Vehicle()}
   if(id==='physics'){await lib.RAPIER.init();const w=new lib.RAPIER.World({x:0,y:-9.81,z:0});w.step();w.free()}
   if(id==='navigation'){await lib.init();if(!lib.generators.generateSoloNavMesh)throw Error('no generator')}
   put(id,true);
  }catch(e){put(id,false,String(e))}
 }
 try{
  const w=new Worker(new URL('./worker.js',import.meta.url),{type:'module'});
  try{await new Promise((resolve,reject)=>{
   const t=setTimeout(()=>reject(Error('worker timeout')),4000);
   w.onmessage=e=>{clearTimeout(t);e.data==='ok'?resolve():reject(Error('worker reply'))};
   w.onerror=()=>{clearTimeout(t);reject(Error('worker unavailable'))};
   w.postMessage('ping');
  });put('worker',true)}finally{w.terminate()}
 }catch(e){put('worker',false,String(e))}
 return results;
}
