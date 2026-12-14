"""Original compact twin-camera FPV headset. No input assets. Units in mm.
Origin at the eye centres, +Y facing out of the lenses, +Z towards the brow.
"""
import argparse
import hashlib
from math import pi, cos, sin, hypot, dist
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from geometry import Mesh, X, Y, Z, IDENTITY, add, sub, mul, local, cross, unit
from bake import encode

NAME = 'lfpv_visor'
D = 'dark'
S = 'lavender'
FRONT = (X, (0,0,-1), Y)
REAR = (X, Z, (0,-1,0))


def roundrect(w,h,r,n=5):
    for corner,(u,v) in enumerate(((1,1),(-1,1),(-1,-1),(1,-1))):
        for i in range(n+1):
            a = (corner + i/n)*pi/2
            yield u*(w/2-r)+r*cos(a),v*(h/2-r)+r*sin(a)


def pad(m, at, w, h, d, r, bevel=0, axes=FRONT, color=D):
    shape = [(0, -d/2), (0,d/2-bevel)]
    if bevel:
        shape += [(bevel*.32,d/2-bevel*.32), (bevel,d/2)]
    bands = [[add(at,local(axes,x,y,z)) for x,y in
              roundrect(w-2*b,h-2*b,max(.15,r-b))] for b,z in shape]
    m.loft(bands,color,caps=True)


def shell(m):
    # A face seal that tapers around the temples, a raised bridge over
    # the nose and two separate curved cheek panels on the front.
    side = [(0,32),(28,32.2),(55,31),(68,29),(74,26),(78,22),
            (81,16),(82,10),(81,-7),(79,-17),(75,-24),(70,-28),
            (62,-31),(42,-33),(29,-32),(23,-30),(19,-26),(14,-17),
            (11,-13),(7,-10),(3,-8.8),(0,-8.5)]
    outline = side + [(-x,z) for x,z in side[-2:0:-1]]
    def ring(y,s,wrap):
        return [(x*s, y-wrap*(x/82)**2, z*s) for x,z in outline]
    profile = [(1,.90,25),(7,.94,25),(15,.975,22),(24,.963,18),
               (25,.945,18),(26,.98,18),(29,1,18),(61,1,15),
               (65,.99,14),(67,.96,14),(68,.93,14),(68.7,.922,14),
               (69,.935,14),(71,.924,14),(73,.88,14),(74,.82,14)]
    rings = [ring(*params) for params in profile]
    m.loft(rings,D)
    # Split the concave bridge at the centre to avoid spanning the nose.
    # Vary normals across the curved cover, never across its outer bevel.
    for k in [0,-1]:
        y,s,w = profile[k]
        for sign in (-1,1):
            end = [(x*sign*s,y-w*(x/82)**2,z*s) for x,z in side]
            centre = (sign*38*s,y-w*(38/82)**2,6*s)
            for p,q in zip(end,end[1:]+end[:1]):
                tri = [centre,p,q]
                if sign*(1 if k else -1)<0: tri.reverse()
                m.plate(tri,D)
                m.normals[-3:] = [mul(unit((2*w*p[0]/(82*s)**2,1,0)), 1 if k else -1)
                                  for p in tri]
    # Front cameras with nested barrel, trim, angled glass and tiny catchlight.
    for s in [-1,1]:
        normal = unit((s*.195,1,0))
        base = (s*44,69,4)
        m.lathe(base, [(14.5,-3.3),(14.5,.3),(13.7,1.35),(12.5,1.65),
                       (12,1.75),(11.55,1.75),(11,1.55),(10,1.4),(9,.65),
                       (8.1,.65),(7.6,1.25),(6.1,1.8),(4,2.1)],
                [D,D,D,D,S,D,D,D,D,D,D,D],32,axis=normal)
        highlight=add(add(base,mul(normal,2.05)),mul(unit((1,-s*.195,0)),-2.5))
        m.cylinder(add(highlight,(0,0,2.25)),1.42,.27,'blue',16,normal)
        m.cylinder(add(highlight,(-.45,.25,2.7)),.56,.25,'white',12,normal)
        # Two soft eye cups behind the shell. The optics sit inside the seal.
        m.lathe((s*34,2,1),[(27,0),(26,6),(25,8),(23,9),(20,8.5),(18,6),
                             (17,3),(15,3.5),(12,5),(7,5.6)],D,32,REAR[2])
        # Diopter wheels under each eye.
        m.lathe((s*35,38,-30),[(9,0),(9,4),(8.5,5),(7,5.7)],D,24,(0,0,-1))
        for i in range(20):
            a=i*pi/10
            m.cylinder((s*35+8.8*cos(a),38+8.8*sin(a),-34),.48,3,D,6)
        # Temples, strap pivots and a narrow, raised trim line.
        axis = (s,0,0)
        side_axes = ((0,s,0),Z,axis)
        pad(m,(s*79,1,8),52,24,9,9,2,side_axes)
        m.lathe((80*s,-12,8),[(10,0),(10,4.2),(8,5.4),(5,5.4),(5,4.8)],D,28,axis)
        pad(m,(s*82,28,7),21,8,3,3,1,side_axes)
        for j in range(6):
            pad(m,(s*81.55,21+j*3.7,4),1.8,12,1.4,.72,.25,side_axes)
        # Antenna hinge and a broad flat paddle, open for flight.
        m.lathe((66*s,39,23),[(10,0),(10,6),(8.5,9)],D,28)
        m.lathe((66*s,39,32),[(7,-1),(7,5.4),(5.6,6.7)],D,24)
        u = unit((1,0,-.105*s))
        axis = unit((.105*s,.08,1))
        v = cross(axis,u)
        rings=[]
        for w,h,b,z in [(10,8,2.7,0),(11,8,2.8,6),(16,8.5,2.9,11),
                        (16.8,8.5,2.8,53),(15.9,8,2.9,56),(12,6,2.5,58)]:
            rings.append([add((66*s,39,33),local((u,v,axis),x,y,z))
                          for x,y in roundrect(w,h,b,4)])
        m.loft(rings,D,caps=True)
    # Top grille and rocker. The thin ribs read as recesses in side light.
    pad(m,(0,42,32),49,19,2,6,.8,IDENTITY)
    for j in range(-6,7):
        pad(m,(j*3.28,42,33.25),1.85,13-abs(j)*.46,1.15,.86,.36,IDENTITY)
    for x in [36,50]:
        m.lathe((x,38,30),[(5.55,0),(5.55,3),(4.2,4),(4.2,5),(3.5,5.4)],D,20)
    # Two small status marks replace branding.
    pad(m,(0,73.95,10),11,1.25,.85,.52,.15,FRONT,S)
    pad(m,(0,74,7.5),5,1.1,.81,.49,.12,FRONT,S)


def band_path():
    # A temple run followed by a rounded back. The old half ellipse was
    # widest beside the lenses and cut into the skull above both ears.
    # Keep full width past the ears, then wrap into the padded battery.
    curves = [
        ((82,-11,9),(84,-32,12),(92,-53,18),(92,-104,20)),
        ((92,-104,20),(92,-155,22),(73,-193,19),(46,-211,18)),
        ((46,-211,18),(32.5,-220,17.5),(16,-225,17),(0,-225,17)),
    ]
    path=[]
    for a,b,c,d in curves:
        for j in range(20):
            t=j/20
            h=1-t
            path.append(tuple(h**3*i + 3*h*h*t*k + 3*h*t*t*l + t**3*r
                              for i,k,l,r in zip(a,b,c,d)))
    return path+[curves[-1][-1]]+[(-x,y,z) for x,y,z in reversed(path)]


def harness(m):
    # Curved brow rest, padded on the pilot's side.
    for x in [-22,22]:
        m.beam((x,22,29),(x,14,55),15,11,D)
    def arc(width,depth,z,r,h,b,sag):
        sections=[]
        for i in range(33):
            a=i/16-1
            # End planes perpendicular to X. Local Y then Z gives +X.
            sections.append([(a*width,depth-sag*a*a+y,z+v-a*a*5)
                             for y,v in roundrect(b,h,r,4)])
        m.loft(sections,D,caps=True)
    arc(62,12,53,5.5,31,14,18)
    arc(60,.5,53,4,29,13,17)
    # Sweep in the actual surface normal so the rear corners keep their
    # thickness. Endpoints sit inside the molded hinge blocks.
    path=band_path()
    belt=[]
    for i,p in enumerate(path):
        tangent=sub(path[min(i+1,len(path)-1)],path[max(0,i-1)])
        normal=unit(cross(Z,tangent))
        belt.append([add(add(p,mul(normal,w)),mul(Z,v))
                     for w,v in roundrect(6,28,2.5,3)])
    m.loft(belt,D,caps=True)
    for s in [-1,1]:
        tangent=unit((.115*s,-1,.115))
        u=unit(cross(tangent,Z))
        k=(u,cross(tangent,u),tangent)
        pad(m,(87.7*s,-48,15),11,34,10,4,1,k)
        pad(m,(88.7*s,-57,16),9,31,4,3,.8,k)
    pack=Mesh()
    battery(pack)
    m.instance(pack,(0,-62,-14))


def battery(m):
    # Rear battery cushion, molded pack, ratchet dial and charge indicators.
    pad(m,(0,-157,31),100,54,27,19,5,REAR)
    pad(m,(0,-173,31),108,52,22,17,5,REAR)
    pad(m,(0,-182,31),96,43,11,14,4,REAR)
    m.lathe((0,-185,31),[(21,0),(21,3.8),(18,5),(17,6),(17,14),(15.8,15.6),
                          (13.6,16),(11.5,15.4)],D,36,REAR[2])
    for i in range(40):
        a=i*pi/20
        m.cylinder((17*cos(a),-198,31+17*sin(a)),.61,6.6,D,7,Y)
    m.cylinder((32,-188.8,29),6,2.2,D,24,Y)
    for x in (26,30,34,38):
        m.cylinder((x,-188,40),.94,1.8,'light_teal',10,Y)


def build():
    m=Mesh()
    shell(m)
    harness(m)
    return m


def verify(m):
    assert len(m.positions)==len(m.colors)==len(m.normals)
    assert all(abs(hypot(*a)-1)<1e-5 for a in m.normals)
    assert all(abs(x)<96 and -264<y<75 and -36<z<92 for x,y,z in m.positions)
    path=band_path()
    assert path[0]==(82,-11,9) and path[-1]==(-82,-11,9)
    assert path[len(path)//2]==(0,-225,17)
    assert all(abs(x)>=89 for x,y,z in path if -131<y<-70)
    assert all(dist(a,b)<8 for a,b in zip(path,path[1:]))
    assert all((x,y,z)==(-u,v,h) for (x,y,z),(u,v,h) in zip(path,reversed(path)))
    for i,(a,b,c) in enumerate(m.faces):
        p,q,r=[m.positions[j] for j in (a,b,c)]
        n=cross(sub(q,p),sub(r,p))
        assert hypot(*n)>1.e-6, (i,p,q,r)
        assert all(sum(x*y for x,y in zip(n,m.normals[k]))>0 for k in (a,b,c)),i
    bounds=[(round(min(a),1),round(max(a),1)) for a in zip(*m.positions)]
    print('XYZ extents in mm',bounds)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--out',type=Path,required=True)
    out=p.parse_args().out
    m=build()
    verify(m)
    data=encode(NAME,m)
    assert data==encode(NAME,build())
    out.mkdir(parents=True,exist_ok=True)
    (out/(NAME+'.mesh')).write_bytes(data)
    print(NAME,len(m.positions),'verts',len(m.faces),'tris',len(data),hashlib.sha256(data).hexdigest())
