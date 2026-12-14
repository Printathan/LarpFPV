"""Build the original held transmitter. Millimetres, Z out through the face.
The neutral pose has 73-79 mm between thumb pads on the supported pilots.
Place one uniformly sized model between them, with no runtime scaling.
"""
import argparse
import hashlib
from math import cos, pi, sin, tau
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'whoops'))
from bake import encode
from geometry import Mesh, X, Y, Z, IDENTITY, add, sub, mul, unit, cross, basis, local, rz


NAME = "lfpv_boxer"
# Original sRGB, metallic, roughness and native material tag. The native
# drawable is restricted to the existing coarse swatches. No texture inputs.
FINISHES = {
    "housing":   ("35383e", .01, .43, "dark"),
    "shell":     ("42454a", .02, .42, "dark"),
    "shoulder":  ("303238", .02, .44, "dark"),
    "grip":      ("25272b", .01, .77, "dark"),
    "webbing":   ("202127", .00, .93, "dark"),
    "stitches":  ("666773", .00, .85, "dark"),
    "black":     ("111218", .02, .69, "dark"),
    "recess":    ("08090d", .00, .94, "dark"),
    "button":    ("24272f", .01, .48, "dark"),
    "rim":       ("515863", .35, .32, "dark"),
    "alloy":     ("878e98", .77, .29, "lavender"),
    "chrome":    ("ced1d6", .83, .23, "white"),
    "blued":     ("545d6a", .67, .30, "dark"),
    "graphite":  ("232630", .35, .27, "dark"),
    "legend":    ("c8cbd3", .04, .43, "lavender"),
    "light":     ("dcdedc", .00, .35, "white"),
    "glass":     ("16181f", .18, .18, "dark"),
    "display":   ("9dbbb8", .00, .31, "light_teal"),
    "pixels":    ("1c3439", .00, .51, "dark"),
    "active":    ("4de7e2", .00, .29, "teal"),
    "led":       ("ff9861", .03, .36, "orange"),
}
SIDES = [(-1, 'L'), (1, 'R')]
TARGETS = {"origin": (0, 0, 0), "antenna": (0, 142.5, -2), "lanyard": (0,-13,24.8)}
for side, key in SIDES:
    TARGETS.update({
        "grip."+key: (83*side, 0, 0),        # Prop attachment just inside shell.
        "palm."+key: (89*side, 0, 0),        # Outer palm contact.
        "stick."+key: (50*side, 12, 45),    # Neutral thumb contact plane.
        "pivot."+key: (50*side, 12, 18.5),
        "fingers."+key: (72*side, 0, -32),  # Gripping fingers on underside.
        "index."+key: (72*side, 48, -19),   # Approximate shoulder contact.
    })


def cap(m, pts, normal, mat):
    """A triangle fan avoids thin slivers along the far edge of long caps."""
    p = tuple(sum(a)/len(pts) for a in zip(*pts))
    idx = len(m.positions)
    m.positions.extend([p] + pts)
    m.normals.extend([normal]*(len(pts)+1))
    m.colors.extend([mat]*(len(pts)+1))
    m.faces.extend((idx, idx+i+1, idx+(i+1)%len(pts)+1) for i in range(len(pts)))


def solid(m, rings, mat, axis=Z):
    materials = [mat]*(len(rings)-1) if isinstance(mat,str) else mat
    m.loft(rings, materials)
    cap(m, rings[0][::-1], mul(axis,-1), materials[0])
    cap(m, rings[-1], axis, materials[-1])


def rounded(w,h,r,q=3):
    """Rounded rectangle, CCW. Keep a straight between corner arcs."""
    r = min(r, min(w,h)/2 - .04)
    assert r > 0
    return [(u*(w*.5-r)+r*cos(a), v*(h*.5-r)+r*sin(a))
            for corner,(u,v) in enumerate(((1,1),(-1,1),(-1,-1),(1,-1)))
            for i in range(q+1) for a in [(corner+i/q)*pi*.5]]


def keycap(m, origin, size, r, mat, bevel=0, frame=IDENTITY, q=3):
    w,h,d = size
    profile = [(0,-d*.5), (0,d*.5-bevel)]
    if bevel:
        profile.append((bevel,d*.5))
    rings = [[add(origin,local(frame, x,y,z)) for x,y in
              rounded(w-2*b,h-2*b,max(.12,r-b),q)] for b,z in profile]
    solid(m, rings, mat, frame[2])


def scale_ring(outline,z,inset):
    return [(x*(1-inset/89), (y+9)*(1-inset/79)-9, z) for x,y in outline]


def body(m):
    """Moulded housing with changing radius and gently tapered sides."""
    half = [(0,-88), (42,-88), (47,-87), (69,-81.5), (75,-79.3), (79.3,-76.5),
            (82.8,-72), (85,-66.5), (85.9,-60), (87.4,-40), (88.5,-21),
            (89,0), (89,22), (88,39), (86,47), (82.6,53.6), (78.2,58.1),
            (72.6,62), (65,65), (54,67), (33,69), (17,69.8), (0,70)]
    outline = half + [(-x,y) for x,y in half[-2:0:-1]]
    profile = [(-23.5,11),(-22.2,7),(-19.7,4),(-16,1.7),(-12,.7),
               (-1.0,0),(-.6,.55),(.45,.55),(.85,0),(12,1),(16,2.3),
               (18.1,4.6),(19,7.4)]
    solid(m, [scale_ring(outline,z,b) for z,b in profile],
          ["housing"]*5+["black"]*2+["shoulder"]*2+["housing"]*2+["shell"])
    # Angular step around the six position row.
    upper = [(39,-35), (42,-34.7), (60,-22), (81,-22), (83,-20), (83.8,17),
             (82,38), (79,47), (72,54), (62,59), (47,62), (23,64), (0,64.5)]
    upper += [(-x,y) for x,y in upper[-2::-1]]
    rings = [scale_ring(upper,z,b) for z,b in ((18.5,0),(19.6,0),(20.6,.9))]
    solid(m, rings, ["black","shell"])
    for s,_ in SIDES:
        rings = []
        # Rubber cheeks sweep in Y. Local rectangle axes are X and -Z.
        for y,xc,w,center,depth,r in [
            (-77.5,67.0,18,-12,17,7),(-74,68,24,-13,25,10),
            (-68,69.2,28.8,-13.4,31.5,13),(-60.8,70.1,30,-13,35,13),
            (-60,70.1,30.5,-13,35.6,13),(-58.9,70.2,30.7,-13,35.6,13),
            (-29,71.7,32,-13,37,14),(0,72,34,-13,38,14),
            (21.5,72.7,32,-13.5,37,14),(26,72.7,31,-13,35,13),
            (30.5,72,30,-9,30,12),(36,71,27,-6,23,10),
            (39,70,25,-6,22,9)]:
            rings.append([(s*xc+x,y,center-z) for x,z in rounded(w,depth,r,5)])
        solid(m, rings, ["shoulder"]*4+["black"]+["grip"]*7, Y)
        for j in range(15):
            y = -52+j*4.9
            z = -32.0 + abs(min(y,0))*.018 + max(0,-y-28)*.026
            x = 71.4*s + s*y*.03
            m.box((x,y,z+.43), (10.5,1.35,.86), "grip",.43,rz(.103*s))
        # Housings for the rear shoulder switches and their push surfaces.
        keycap(m,(s*70,48,-10),(27,30,18),8,"shoulder",2.2,(X,mul(Y,-1),mul(Z,-1)),5)
        keycap(m,(s*71.5,57,-9),(19,13,15),4.5,"black",1.1,(X,mul(Z,-1),Y))
        keycap(m,(s*71.5,64.9,-9),(15,11,7),3.5,"button",1.4,(X,mul(Z,-1),Y))
        m.lathe((s*78,44,-17.8),[(2.85,0),(2.85,1.4),(2.5,1.9)],"black",12,mul(Z,-1))
        m.cylinder((s*78,44,-19.6),1.05,.3,"recess",6,mul(Z,-1))


def gimbal(m,s):
    x, y = 50*s, 12
    center = (x,y,20.3)
    # Raised, bevelled ring with a sunken inner face and double radial chamfer.
    m.lathe(center, [(32.9,-.65),(32.1,.4),(31.5,1.35),(30.5,1.94),(29.7,2.05),
                     (27.7,2.05),(26.5,1.8),(25.4,.95),(24.8,.56),(24.8,.12)],
            ["housing","rim","shell","shell","shoulder","graphite","rim","graphite","black"],48)
    m.lathe(center,[(24.7,.08),(24.6,.6),(24.2,.94)],"housing",48)
    for j in range(4):
        a = j*pi*.5
        m.box((x+21.3*cos(a),y+21.3*sin(a),21.39),(4.8,.56,.38),"legend",frame=rz(a))
    for u,v in ((-11.5,17),(11.5,17),(-11.5,-17),(11.5,-17),(21.1,-7)):
        at = (x+s*u,y+v,21.12)
        m.lathe(at,[(2.12,0),(1.95,.44),(1.75,.62)],["black","graphite"],12)
        m.cylinder(add(at,(0,0,.55)),1.01,.28,"recess",6)
    keycap(m,(x,y,21.63),(36,25,1.4),2.8,"rim",.47)
    keycap(m,(x,y,22.3),(34,23,1.5),2.1,"black",.6)
    keycap(m,(x,y,22.8),(30.4,19.4,1.4),1.7,"button",.45)
    keycap(m,(x,y,23.46),(27,11,1.3),1.35,"recess",.35)
    for j in [-1,1]:
        keycap(m,(x+j*8.65,y,24.15),(5.3,7.2,1.25),.82,"graphite",.3,q=2)
        m.box((x+j*14.7,y,23.3),(1.5,17,.76),"graphite",.27)
    m.lathe(center,[(5.2,3.1),(4.8,4.3),(3.3,4.9),(2.4,5.3),(2.35,10.3),
                    (3.53,10.75),(3.53,11.5),(3.13,11.8),(3.13,12.15),
                    (3.53,12.4),(3.53,16.9),(3.17,17.1),(3.17,17.68),
                    (3.53,17.9),(3.53,21.51),(4.4,22.72),(4.4,23.5),
                    (4,23.78),(2.55,23.78),(2.1,23.35)],
            ["black","blued","alloy","chrome","chrome","alloy","graphite","blued",
             "alloy","chrome","alloy","blued","alloy","chrome","alloy","chrome",
             "chrome","alloy","blued"],20)
    for j in range(12):
        a = tau*j/12
        at = (x+3.55*cos(a),y+3.55*sin(a),44.41)
        m.box(at,(1.26,.87,1.18),"chrome",.18,rz(a))
        for zz,h in ((34.8,4.14),(39.92,3.13)):
            m.box((x+3.48*cos(a),y+3.48*sin(a),zz),(.39,.49,h),"alloy",frame=rz(a))
    m.cylinder((x,y,43.59),1.8,.18,"graphite",12)


def toggle(m, s, x, y, long, angle):
    at = (x*s,y,19.0)
    m.lathe(at,[(6.7,.25),(6.35,1.8),(5.2,2.35),(4.2,3)],
            ["black","graphite","button"], 20)
    m.lathe(at, [(3.9,2.83),(4,3.16),(4,4.72),(3.5,5.1)],"alloy",8)
    m.lathe(at, [(2.78,4.8),(2.78,6.2),(2.53,6.42)], "chrome",16)
    m.cylinder(add(at,(0,0,6.36)),1.9,.33,"recess",12)
    direction = unit((s*(.055 if long else .22),angle,1))
    stalk = add(at,(0,0,5.6))
    h = 16.6 if long else 13.5
    m.lathe(stalk,[(1.26,0),(1,4.1),(1.04,h-7),(1.3,h-6)], "chrome",12,direction)
    keycap(m,add(stalk,mul(direction,h-3)), (4.6,2.26,7.5),.86,"chrome",.56,basis(direction),2)


def dial(m,s):
    at = (27*s,59.4,19)
    m.lathe(at,[(6.53,.1),(6.53,1.35),(5.85,2.36),(5.62,3.7),(5.28,12.4),
                (4.71,13.05)],["black","rim","black","grip","button"],24)
    for i in range(16):
        a = tau*i/16
        m.box((at[0]+5.3*cos(a), at[1]+5.3*sin(a),27.33),(.73,1.01,7.95),
              "button",.21,rz(a))
    a = 1.57+.72*s
    m.box((at[0]+2.5*cos(a), at[1]+2.5*sin(a),32.08),(4.24,.84,.38),
          "legend",.24,rz(a))
    for j in range(-3,4):
        a= -pi*.5 + j*.36
        m.box((at[0]+8*cos(a), at[1]+8*sin(a),20.73),(1.5 if j==0 else .72,.45,.38),
              "legend",frame=rz(a))


def trim(m,p,angle):
    fr = rz(angle)
    keycap(m,p,(15,5.6,1.33),1.7,"black",.38,fr,q=2)
    for s in (-1,1):
        keycap(m,add(p,local(fr,s*2.93,0,1.33)),(5.73,3.87,2.45),.81,"button",.52,fr,q=2)
        for x in [2.35,3.61,4.87]:
            m.box(add(p,local(fr,x*s,0,2.55)),(.47,2.82,.54),"rim",frame=fr)


def centre_panel(m):
    keycap(m,(0,36,20.53),(28,15.5,1.1),4,"shoulder",.5)
    # Renderable speaker grille with a few alternating rows.
    for j in range(-2,3):
        for i in range(-5,6):
            x = 2.21*(i+(j%2)*.5)
            if abs(x) > 11.5 or (abs(x)>10.2 and abs(j)==2):
                continue
            m.cylinder((x,36+j*2.14,21.01),.73,.22,"recess",8)
    # Power button with its illuminated international standby symbol.
    keycap(m,(0,17.4,20.47),(30.3,11.9,1.8),5.4,"black",.45)
    keycap(m,(0,17.4,21.51),(28.5,10.45,2.37),4.8,"button",.55)
    arc = [(2.45*cos(a),17.6+2.45*sin(a),22.8)
           for i in range(13) for a in [2.23+4.97*i/12]]
    m.cable(arc,.335,"legend",6)
    m.box((0,19.25,22.77),(.76,3.1,.48),"legend",.17)
    keycap(m,(0,11.56,21.24),(13.3,1.9,.78),.76,"active",.22)
    # Lanyard boss and closed stainless eyelet. Axis across the controller.
    m.lathe((0,-13,20),[(4.52,0),(4.52,1.56),(4.08,2.14)],"alloy",12)
    m.lathe((0,-13,24.8),[(4.51,-1.42),(4.51,1.42),(4.08,1.82),(2.68,1.82),
                          (2.34,1.48),(2.34,-1.48),(2.68,-1.82),(4.08,-1.82),
                          (4.51,-1.42)], "chrome",24,X,False)
    # Six discrete mode keys. The active key is mint.
    for i in range(6):
        x = (i-2.5)*13.28
        keycap(m,(x,-29.4,20.54),(10.48,5.84,1.47),2.51,"black",.35,q=2)
        keycap(m,(x,-29.4,21.24),(9.35,4.53,1.76),2.06,
               "light" if i!=2 else "active",.42,q=3)
        digit(m,x,-29.4,22.19,str(i+1),.31,"pixels")
    for s,_ in SIDES:
        trim(m,(s*12.5,-3,20.85),pi/2)
        trim(m,(s*30.5,-19.9,20.86),0)


def digit(m,x,y,z,c,k=1,ink="pixels"):
    bars = [(0,4,4,1),(2,2,1,3),(2,-2,1,3),(0,-4,4,1),
            (-2,-2,1,3),(-2,2,1,3),(0,0,4,1)]
    on = ["012345","12","01643","01623","5612","05623","056234","012","0123456","012356"]
    for seg in on[int(c)]:
        u,v,w,h = bars[int(seg)]
        m.box((x+u*k,y+v*k,z),(w*k,h*k,.22),ink)


def readout(m):
    keycap(m,(0,-58.45,18.62),(80.1,41.7,2.83),3.65,"black",1.07,q=4)
    keycap(m,(0,-58.45,19.98),(77.6,39.4,1.17),2.31,"glass",.39)
    keycap(m,(0,-58.45,20.53),(56.1,32.67,.89),.74,"display",.35,q=2)
    # A small original segmented flight-timer page. All marks are real geometry.
    def ink(x,y,w,h):
        m.box((x,-58.45+y,21.04),(w,h,.29),"pixels")
    ink(0,9.3,51,.48)
    for j in range(5):
        h = .84+.69*j
        ink(-24.7+j*2.15,10.91+h*.5,1.47,h)
    for j,d in enumerate("0412"):
        digit(m, -11.85+7.09*j+float(j>=2)*2.42,-56.84,21.04,d,1.09)
    for j in (-1,1):
        ink(0,1.6+j*1.98,1.24,1.35)
        ink(20.4,12.36+j*1.7,9,.54)
        ink(20.4+j*4.37,12.36,.53,3)
        ink(19.2+j*1.1,12.36,1.45,1.97)
        ink(20*j,1.2,.5,10)
        ink(20*j,2.8*j,3.23,1.48)
    ink(25.47,12.4,.88,1.51)
    for j in range(4):
        x = -19+12.6*j
        ink(x,-9,.56,5.41)
        ink(x,-9,9,.52)
        ink(x+[1.65,-.54,0,2.13][j],-9,1.59,2.32)
    ink(0,-13.81,51,.5)
    # Function keys, page stack and horizontally mounted metal roller.
    for s,_ in SIDES:
        keycap(m,(s*72.4,-30.6,19.04),(17.75,8.73,1.98),2.1,"black",.44)
        keycap(m,(s*72.4,-30.6,20.15),(16.3,7.11,2.16),1.5,"button",.46)
        for j in (-1,0,1):
            m.box((s*72.4+1.7*j,-30.5,21.2),(.49,2.84,.31),"rim")
    for j in range(4):
        y = -37.3-j*9.8
        keycap(m,(-58.4,y,19.28),(17.5,7.7,2.37),3.68,"black",.43)
        keycap(m,(-58.4,y,20.52),(15.7,6.37,2.12),2.97,"button",.57)
        for i in [-1,1]:
            if j in [1,2]:
                m.box((-58.4+i*.73,y,21.65),(.71,2.1,.3),"legend",frame=rz(i*(j*2-3)*.63))
            else:
                m.box((-58.4,y+i*.82,21.65),(3.59,.46,.24),"legend")
    keycap(m,(58.5,-52.6,19.57),(14.9,29.41,2.41),3.44,"black",.63)
    m.lathe((58.5,-65,20.1),[(4.6,0),(5.8,.86),(5.8,23.7),(4.6,24.58)],
            "graphite",16,Y)
    for j in range(15):
        m.cylinder((58.5,-63.9+j*1.52,20.1),6.1,.81,"rim",16,Y)




def back(m):
    inv = (X, mul(Y,-1), mul(Z,-1))
    def panel(x,y,z,w,h,d,r,mat,b=.7):
        keycap(m,(x,y,z),(w,h,d),r,mat,b,inv)
    # Rear battery cover with seams, catch and ridges.
    panel(0,-50,-22.7,110,67,5.5,5,"black")
    panel(0,-50,-24.6,108,65,4.3,4.5,"shoulder",1.6)
    panel(0,-58,-26.1,107,49,2.36,4,"housing")
    panel(0,-26.5,-26,42,15,3,2,"black")
    panel(0,-26.4,-27.5,20,14,3,1.4,"grip")
    for i in range(6):
        m.box((0,-21.8-1.85*i,-29.05),(17.4,.94,.84),"button")
    for s,_ in SIDES:
        m.box((s*28,-25.6,-26.86),(6.1,16,4.5),"shoulder",1)
        for j in range(2):
            panel(s*55.4,-43-6.5*j,-24,3.1,5.7,3.1,.65,"black")
    for i in range(13):
        panel((i-6)*3.54,-9.5,-23.47,1.74,10,.91,.74,"recess",.28)
    # Recessed module bay and its two guides, below the folded fabric handle.
    panel(0,25,-23.3,73,54,4.4,4,"shoulder",1.6)
    panel(0,25,-25,61,50,3.3,4,"housing",1.4)
    panel(0,26,-26.4,51,45,2.4,2,"recess")
    panel(0,26,-27.3,45,41,1.5,1.4,"grip",.44)
    for s,_ in SIDES:
        panel(s*27.2,28,-27.6,4,41,2.6,1,"graphite")
        panel(s*48,49,-23.1,10,28,6,2.6,"black",1)
        for j in [-1,1]:
            m.cylinder((s*48,49+j*9,-25.25),1.68,1.35,"blued",10,inv[2])
    # Stowed strap, edge piping and short parallel stitches.
    panel(0,49,-29,113,21,4.79,2,"webbing",1.1)
    for s,_ in SIDES:
        m.cylinder((-53,49+s*9.24,-31.27),.67,106,"grip",8,X)
        panel(s*52,49,-26.36,7,19.4,7.7,1.3,"webbing")
        for j in range(20):
            m.box((-48.45+j*5.1,49+s*7.8,-31.41),(3.13,.61,.36),"stitches")
    # USB data port and paired accessory jacks on the top edge.
    end = (X,mul(Z,-1),Y)
    keycap(m,(0,69,-14),(32,10,3.1),2.2,"black",.63,end)
    keycap(m,(0,70.4,-14),(10,4,1.1),1.85,"alloy",.35,end)
    keycap(m,(0,70.92,-14),(8.42,2.6,.58),1.21,"recess",.16,end)
    for s,_ in SIDES:
        m.cylinder((s*28,65.9,-6),4.3,4.4,"black",16,Y)
        m.cylinder((s*28,69.2,-6),2.39,1.44,"alloy",12,Y)
        m.cylinder((s*28,70.33,-6),1.56,.52,"recess",12,Y)
    keycap(m,(0,-87,-5),(22,8.7,2),2.1,"black",.38,(X,Z,mul(Y,-1)))


def antenna(m):
    base = (0,65,-2)
    m.lathe(base,[(6.9,0),(6.9,6),(5.9,6.5),(5.32,7.61),(5.32,16),
                  (4.73,17.2),(4.51,18.1),(4.51,20),(4.12,20.4)],
            ["graphite","rim","blued","grip","button","black","button","black"],20,Y)
    for j in range(18):
        a=tau*j/18
        m.box((5.28*cos(a),76.92,-2+5.28*sin(a)),(.87,7.7,.6),"grip",
              frame=((cos(a),0,sin(a)),Y,(-sin(a),0,cos(a))))
    m.cylinder((-4.6,86.7,-2),4.82,9.2,"button",18,X)
    for s,_ in SIDES:
        m.cylinder((s*4.5,86.7,-2),1.6,.53,"alloy",10,mul(X,s))
    m.lathe(base,[(3.81,21.3),(3.51,26.7),(2.54,28.2),(2.39,67.4),
                  (3.1,68.5),(3.2,72),(4.91,73.45),(5.31,76.3)],
            ["button","black","shoulder","button","graphite","button","button"],18,Y)
    # Horizontal T. Edge chamfer and two end caps stay clear of the centre seam.
    keycap(m,(0,142.5,-2),(67,9,6.52),3.04,"shoulder",.85,q=5)
    keycap(m,(0,142.85,1.21),(63,6.1,.69),2.34,"housing",.26)
    for s,_ in SIDES:
        m.box((s*29.2,142.76,1.57),(.61,4.42,.25),"button")


def build():
    """One complete transmitter in millimetres with original finish names."""
    m = Mesh()
    body(m)
    for s,_ in SIDES:
        gimbal(m,s)
        toggle(m,s,70.7,52.9,False,.64)
        toggle(m,s,51.3,57.9,True,.31)
        dial(m,s)
    centre_panel(m)
    readout(m)
    back(m)
    antenna(m)
    return m


def native(m):
    """Make a view of the geometry for tools/whoops/bake.py encode()."""
    return Mesh(m.positions,m.normals,[FINISHES[c][3] for c in m.colors],m.faces)


# Keep the arm solver's neutral contacts in sync with these dimensions.
HELD_SCALE = .84

def held():
    m = native(build())
    m.positions = [mul(p,HELD_SCALE) for p in m.positions]
    return m


def generate(out):
    original=native(build())
    assert hashlib.sha256(encode(NAME, original)).hexdigest() == 'b1fbc91264a4653e681d259de08c55cf1241ad3665873b23f22d8cb72fa9c51e'
    m=held()
    assert original.faces == m.faces and original.normals == m.normals
    assert original.colors == m.colors
    assert all(mul(p,HELD_SCALE)==q for p,q in zip(original.positions,m.positions))
    assert all(abs(a-b)<.001 for a,b in zip(mul(TARGETS['stick.R'],HELD_SCALE),(42,10.08,37.8)))
    data=encode(NAME,m)
    out.mkdir(parents=True,exist_ok=True)
    (out/(NAME+'.mesh')).write_bytes(data)
    print(NAME,len(m.positions),'verts',len(m.faces),'tris',len(data),hashlib.sha256(data).hexdigest())


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,required=True)
    generate(parser.parse_args().out)
