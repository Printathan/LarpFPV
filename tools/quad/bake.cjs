// Offline importer for the pinned CC0 Innerscene GLB. No external files or npm dependencies.
const fs=require('fs'), z=require('zlib'), assert=require('assert');
const b=fs.readFileSync('freestyle.glb');
assert.equal(require('crypto').createHash('sha256').update(b).digest('hex'),'f2d97d9d75527b52cebf401940d0f58deb117bbd31e5d9a7e3e9e5194d825c5e');
const j=JSON.parse(b.subarray(20,20+b.readUInt32LE(12))),start=28+b.readUInt32LE(12);
function view(i){const v=j.bufferViews[i],off=start+(v.byteOffset||0);assert(!v.byteStride);return b.subarray(off,off+v.byteLength)}
function access(i){let a=j.accessors[i],v=view(a.bufferView),T=a.componentType===5126?Float32Array:Uint16Array;return new T(v.buffer,v.byteOffset+(a.byteOffset||0),a.count*({SCALAR:1,VEC2:2,VEC3:3}[a.type]))}
function png(i){
 let src=view(j.images[i].bufferView),parts=[];
 assert.equal(src.subarray(16,29).toString('hex'),'00000800000008000802000000');
 for(let p=8;p<src.length;){let n=src.readUInt32BE(p);if(src.toString('ascii',p+4,p+8)==='IDAT')parts.push(src.subarray(p+8,p+8+n));p+=12+n}
 let data=z.inflateSync(Buffer.concat(parts)),stride=6145;
 for(let y=0;y<2048;y++){
  let base=y*stride,f=data[base];if(!f)continue;
  for(let k=1;k<stride;k++){
   let p=base+k,a=k>3?data[p-3]:0,u=y?data[p-stride]:0,c=k>3&&y?data[p-stride-3]:0;
   let da=Math.abs(u-c),du=Math.abs(a-c),dc=Math.abs(a+u-2*c);
   data[p]+=f===1?a:f===2?u:f===3?(a+u)>>1:da<=du&&da<=dc?a:du<=dc?u:c;
  }
 }
 return data
}
let verts=[],inds=[],groups=[];
for(let [ni,node] of j.nodes.entries()){
 if(node.mesh===undefined)continue;
 let tr=node.translation||[0,0,0],rotor=node.name.startsWith('Propeller'),begin=inds.length;
 for(let p of j.meshes[node.mesh].primitives){
  let m=j.materials[p.material].pbrMetallicRoughness,tex=png(j.textures[m.baseColorTexture.index].source);
  let pos=access(p.attributes.POSITION),norm=access(p.attributes.NORMAL),uv=access(p.attributes.TEXCOORD_0),base=verts.length/13;
  for(let v=0;v<pos.length/3;v++){
   let idx=(Math.floor(uv[2*v+1]*2048)&2047)*6145+1+(Math.floor(uv[2*v]*2048)&2047)*3;
   for(let k=0;k<3;k++)verts.push(pos[3*v+k]+tr[k]);
   for(let k=0;k<3;k++)verts.push(norm[3*v+k]);
   for(let k=0;k<3;k++)verts.push(tex[idx+k]/255*Math.sqrt(m.baseColorFactor?.[k]??1));
   verts.push(m.roughnessFactor??1,rotor?tr[0]:0,rotor?tr[2]:0,rotor?(node.name.includes('(CW)')?1:-1):0)
  }
  for(let ix of access(p.indices))inds.push(base+ix)
 }
 groups.push({name:node.name,first:begin,count:inds.length-begin})
}
fs.writeFileSync('vertices.bin',Buffer.from(new Float32Array(verts).buffer));fs.writeFileSync('indices.bin',Buffer.from(new Uint32Array(inds).buffer));
console.log(verts.length/13,'vertices',inds.length/3,'triangles');fs.writeFileSync('groups.json',JSON.stringify(groups,null,2))