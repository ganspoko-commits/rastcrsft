import {build} from 'esbuild';
import fs from 'node:fs';
import {createHash} from 'node:crypto';
import {zipSync,strToU8} from 'fflate';
const json=p=>JSON.parse(fs.readFileSync(p,'utf8'));
const lock=json('package-lock.json').packages;
const catalog={schema:1,profile:'naturalworld',version:'1.0.0',signed:false,modules:[]};
const bundles={
 terrain:['import iso from "isosurface";export const {surfaceNets,marchingCubes,marchingTetrahedra}=iso;export {zipSync,unzipSync,zlibSync,unzlibSync} from "fflate"',['isosurface','fflate']],
 graphics:['export * from "three";export {GLTFLoader} from "three/addons/loaders/GLTFLoader.js";export {MeshBVH,acceleratedRaycast} from "three-mesh-bvh";export {MeshoptDecoder} from "meshoptimizer/decoder"',['three','three-mesh-bvh','meshoptimizer']],
 actors:['export * as ecs from "bitecs";export * as ai from "yuka"',['bitecs','yuka']],
 physics:['export {default as RAPIER} from "@dimforge/rapier3d-compat"',['@dimforge/rapier3d-compat']],
 navigation:['export * from "recast-navigation";export * as generators from "recast-navigation/generators"',['recast-navigation','@recast-navigation/wasm','@recast-navigation/core','@recast-navigation/generators']]
};
fs.mkdirSync('dist',{recursive:true});
for(const [id,[contents,deps]] of Object.entries(bundles)){
 const result=await build({stdin:{contents,resolveDir:process.cwd()},bundle:true,format:'esm',target:'es2020',platform:'browser',minify:true,write:false,legalComments:'inline'});
 const code=result.outputFiles[0].contents;
 const files={'index.js':code};
 const packages=deps.map(k=>{
 const dir='node_modules/'+k,p=json(dir+'/package.json'),l=lock[dir];
 const license=fs.readdirSync(dir).find(n=>/^license(\.md)?$/i.test(n));
 files['licenses/'+k.replace('/','-')+'.txt']=fs.readFileSync(dir+'/'+license);
 return {name:k,version:p.version,license:p.license,source:l.resolved,integrity:l.integrity};
 });
 const entry={id,version:'1.0.0',entry:'index.js',packages};
 files['module.json']=strToU8(JSON.stringify(entry,null,2));
 const zip=zipSync(files,{level:6,mtime:new Date(2020,0,1)});
 const path=id+'-1.0.0.zip';
 fs.writeFileSync('dist/'+path,zip);
 catalog.modules.push({...entry,path,bytes:zip.length,unpackedBytes:Object.values(files).reduce((a,b)=>a+b.length,0),sha256:createHash('sha256').update(zip).digest('hex')});
 console.log(id,zip.length,code.length);
}
fs.writeFileSync('dist/catalog.json',JSON.stringify(catalog,null,2));
