"""Generate only geometry and placement metadata from the CC0 quad. No game input."""
import sys,math,struct,collections
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))

from mesh_quality import build_mesh

# Material names mapped to known mip-safe swatches in the gate donor.
chips = dict(rubber='dark',carbon='dark',gunmetal='blue',metal='lavender',
             silver='white',amber='orange',lens='teal',ceramic='white',slate='dark')
def finish(c):
    r,g,b,k=c
    if 10<=k<=13 or k==15: return 'amber'
    if k in (6,7,8,9) and b>r*1.35 and b>.23: return 'gunmetal'
    if k==3 and b>r*1.6 and b>.075: return 'slate'
    if r>.32 and g<r*.84: return 'amber'
    if g>.66: return 'silver' if g>.69 else 'ceramic'
    if g>.46: return 'metal'
    if g>.19: return 'gunmetal'
    if k==5 and b>r*1.3: return 'lens'
    if k==2 and b>r: return 'carbon'
    if k in (6,7,8,9) and g>.08: return 'slate'
    return 'rubber' if max(r,g,b)<.045 else 'carbon'

def assemble(mesh):
    pos,nrm,col,faces=mesh
    P,N,C,T=[],[],[],[]
    ids={}
    # Use the shared UV point across faces of the same material. Split seams only.
    names=list(chips)
    for f in faces:
        a,b,c=(finish(col[i]) for i in f)
        tag=b if b==c else a
        tri=[]
        for i in f:
            key=i,tag
            if key not in ids:
                ids[key]=len(P)
                P.append(pos[i]);N.append(nrm[i]);C.append((names.index(tag),0,0,1))
            tri.append(ids[key])
        T.append(tuple(tri))
    # A printed racing stripe and four charge markings on each exposed side
    # of the pack. Units below are mm. The strap occupies -16 to +4 mm.
    def label(origin,u,v,normal,tag):
        start=len(P)
        for x,y in [(0,0),(1,0),(1,1),(0,1)]:
            P.append(tuple((o+x*a+y*b)*.001 for o,a,b in zip(origin,u,v)))
            N.append(normal);C.append((names.index(tag),0,0,1))
        T.extend([(start,start+1,start+2),(start,start+2,start+3)])
    for sign in (-1,1):
        def side(y,h,w,d,tag):
            label((17.84*sign,y if sign>0 else y+w,h),(0,w*sign,0),(0,0,d),(sign,0,0),tag)
        side(7,44,25,2,'amber')
        for i in range(4): side(8+i*6,49,4,10,'ceramic' if i!=3 else 'amber')
    label((-14,8,74.5),(28,0,0),(0,3,0),(0,0,1),'amber')
    label((-14,12.5,74.5),(28,0,0),(0,1.2,0),(0,0,1),'silver')
    for i in range(3):
        label((-13+i*8,19,74.5),(5,0,0),(4,10,0),(0,0,1),'amber' if i==0 else 'ceramic')
    assert len(P)<65536 and len(T)<65536
    assert all(abs(math.hypot(*n)-1)<1e-5 for n in N)
    assert all(C[i]==C[j]==C[k] for i,j,k in T)
    print('swatches',collections.Counter(names[c[0]] for c in C))
    return P,N,C,T


sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'zdr'))
import glb2zdr as z
from glb2zdr import pad, cull_words
import hashlib
p,n,c,t=build_mesh()
def subset(group):
    ids=[i for i,col in enumerate(c) if (col[3]==group if group else col[3] not in range(10,14))]
    lookup={x:i for i,x in enumerate(ids)}
    ts=[tuple(lookup[i] for i in tri) for tri in t if tri[0] in lookup]
    ps=[p[i] for i in ids]
    if group:
        x=(-1 if group==10 else 1)*.07954951375722885
        ps=[(a-x,b-.07954951375722885,h-.0303) for a,b,h in ps]
        assert max(a*a+b*b for a,b,h in ps)<.066**2
    return ps,[n[i] for i in ids],[c[i] for i in ids],ts

def emit(name,mesh):
    pos,nrm,rgba,tris=mesh
    words,dec,off,scl=z.quantise(pos)
    nv=len(pos)
    vd=bytearray()
    for word in words: vd.extend(struct.pack('<Q',word))
    for normal in nrm: vd.extend(struct.pack('<I',z.octa_encode(normal)))
    vd.extend(bytes([255])*4*nv)
    for color in rgba:
        uv=z.ATLAS[list(chips.values())[color[0]]][1]
        vd.extend(struct.pack('<hh',*(round(q*8192) for q in uv)))
    ms=z.split_meshlets(tris)
    nref, ntri = sum(len(r) for r, _ in ms), len(tris)
    if len(ms) > 2048:
        raise ValueError(f"{len(ms)} meshlets: the triangle word holds an 11-bit meshlet number (max 2048)")
    wide = nv > 0x10000
    md = bytearray(struct.pack("<III", len(ms) | (0 if wide else 0x80000000), ntri, nref))
    descs, trw, refw, fr, ft = bytearray(), bytearray(), bytearray(), 0, 0
    for k, (refs, ts) in enumerate(ms):
        if fr >= 1 << 17 or ft >= 1 << 17:
            raise ValueError("first ref/triangle past 2^17: the meshlet record cannot hold it")
        rad, cw = cull_words([dec[r] for r in refs])
        a = (len(refs) - 1) | (len(ts) - 1) << 7 | (fr >> 16) << 14 | (ft >> 16) << 15
        descs += struct.pack("<HHHHQ", a, rad, fr & 0xFFFF, ft & 0xFFFF, cw)
        trw += b"".join(struct.pack("<I", t[0] | t[1] << 7 | t[2] << 14 | k << 21) for t in ts)
        refw += struct.pack(("<%dI" if wide else "<%dH") % len(refs), *refs)
        fr, ft = fr + len(refs), ft + len(ts)
    md += descs + trw + refw
    md += bytes(pad(len(md), 16) - len(md))


    lo,hi=z.box_of(dec)
    centre=[(lo[k]+hi[k])/2 for k in range(3)]
    bounds=struct.pack('<12f',*centre,math.dist(lo,hi)/2,*lo,0,*hi,0)
    guid=hashlib.blake2b(name.encode(),digest_size=8).digest()
    payload=struct.pack('<I6f',nv,*off,*scl)+bounds+guid+vd+md
    (Path(__file__).resolve().parents[2]/'loader/quad'/(name+'.mesh')).write_bytes(payload)

emit('lfpv5_frame',assemble(subset(0)))
emit('lfpv5_static',assemble((p,n,c,t)))
for g,suffix in [(10,'a'),(11,'b')]:
    ps,ns,_,ts=subset(g)
    emit('lfpv5_rotor_'+suffix,(ps,ns,[(list(chips).index('amber'),0,0,1)]*len(ps),ts))
