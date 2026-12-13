"""Offline native quad mesh. All distances are metres in the drawable frame."""
import json
import math
import struct
from pathlib import Path

_SOURCE = Path(__file__).resolve().parent.parent / "quad"
# Geometric vertex budgets before splitting hard edges and colour seams.
_LIMITS = (650, 680, 3900, 3100, 1250, 1450, *([2110]*4), *([2120]*4), 1300, 218)


def _dot(a, b):
    return a[0]*b[0] + a[1]*b[1] + a[2]*b[2]


def _face(a, b, c):
    x,y,z = b[0]-a[0], b[1]-a[1], b[2]-a[2]
    u,v,w = c[0]-a[0], c[1]-a[1], c[2]-a[2]
    return y*w-z*v, z*u-x*w, x*v-y*u


def _reduce(points, normals, faces, limit):
    # Collapse to existing endpoints only. Use the displacement out of the
    # local tangent planes to favour flat areas over creases and silhouettes.
    adj = [set() for p in points]
    for i, f in enumerate(faces):
        for j in f:
            adj[j].add(i)
    fixed = set()
    for axis in range(3):
        for fn in (min, max):
            fixed.add(fn(range(len(points)), key=lambda i: points[i][axis]))
    count = sum(bool(links) for links in adj)
    while count > limit:
        edges = []
        for a, links in enumerate(adj):
            if not links or a in fixed:
                continue
            p = points[a]
            best = math.inf
            for b in sorted({j for i in links for j in faces[i]} - {a}):
                q = points[b]
                d = p[0]-q[0], p[1]-q[1], p[2]-q[2]
                cost = _dot(d,d) + 60*max(abs(_dot(d,n)) for n in normals[a])**2
                if cost < best:
                    best, target = cost, b
            if best < math.inf:
                edges.append((best,a,target))
        previous = count
        busy = set()
        for _,a,b in sorted(edges):
            if a in busy or b in busy:
                continue
            shared = adj[a] & adj[b]
            if len(shared) != 2:
                continue
            na = {j for i in adj[a] for j in faces[i]} - {a}
            nb = {j for i in adj[b] for j in faces[i]} - {b}
            if len(na & nb) != 2 or len(na | nb) <= 4:
                continue
            # Reject folds and zero-area results before changing connectivity.
            changes = {}
            for i in adj[a] - shared:
                f = faces[i]
                new = tuple(b if j == a else j for j in f)
                n = _face(*(points[j] for j in f))
                m = _face(*(points[j] for j in new))
                if _dot(n,m) <= .25*math.hypot(*n)*math.hypot(*m):
                    break
                changes[i] = new
            else:
                for i in shared:
                    for j in faces[i]:
                        adj[j].remove(i)
                    faces[i] = None
                for i, f in changes.items():
                    faces[i] = f
                    adj[b].add(i)
                adj[a].clear()
                busy.update((a,b))
                count -= 1
                if count <= limit:
                    break
        if previous == count:
            break


def build_mesh():
    """Return drawable positions, unit normals, (sRGB r,g,b,group), triangles."""
    vertices = list(struct.iter_unpack('<13f', (_SOURCE/'vertices.bin').read_bytes()))
    indices = list(struct.iter_unpack('<3I', (_SOURCE/'indices.bin').read_bytes()))
    groups = json.loads((_SOURCE/'groups.json').read_text())
    pos, nrm, col, tris = [], [], [], []
    for k, group in enumerate(groups):
        start = group['first']//3
        source = indices[start:start+group['count']//3]
        points, attrs, faces, lookup, ids = [], [], [], {}, {}
        for f in source:
            for i in f:
                if i in ids:
                    continue
                x,y,z,u,v,w,r,g,b = vertices[i][:9]
                p = (-x,z,y+.001647)
                j = lookup.setdefault(p,len(points))
                if j == len(points):
                    points.append(p)
                    attrs.append({})
                ids[i] = j
                attrs[j][(-u,w,v)] = (r,g,b,k)
            face = tuple(ids[i] for i in f)
            if len(set(face)) == 3:
                faces.append(face)
        # Omit enclosed motor winding detail and tiny board components as
        # whole connected shells, without cutting holes in larger surfaces.
        if 6 <= k <= 9 or k == 14:
            neighbors = [set() for p in points]
            for a,b,c in faces:
                neighbors[a].update((b,c))
                neighbors[b].update((a,c))
                neighbors[c].update((a,b))
            keep = set()
            visited = set()
            for j in range(len(points)):
                if j in visited:
                    continue
                shell, todo = set(), [j]
                while todo:
                    i = todo.pop()
                    if i not in shell:
                        shell.add(i)
                        todo.extend(neighbors[i] - shell)
                visited.update(shell)
                if k == 14:
                    if max(max(axis)-min(axis) for axis in zip(*(points[i] for i in shell))) < .005:
                        continue
                elif len(shell) == 340:
                    continue
                keep.update(shell)
            faces = [f for f in faces if f[0] in keep]
        _reduce(points,attrs,faces,_LIMITS[k])
        cache = {}
        for f in faces:
            if not f:
                continue
            normal = _face(*(points[j] for j in f))
            length = math.hypot(*normal)
            if length < 1e-14:
                continue
            unit = tuple(x/length for x in normal)
            tri = []
            for j in f:
                n = max(attrs[j], key=lambda n: _dot(n,unit))
                color = attrs[j][n]
                if _dot(n,unit) < .25:
                    n = unit
                key = j,n
                if key not in cache:
                    cache[key] = len(pos)
                    pos.append(points[j])
                    size = math.hypot(*n)
                    nrm.append(tuple(x/size for x in n))
                    col.append(color)
                tri.append(cache[key])
            tris.append(tuple(tri))
    if len(pos) >= 60000 or len(tris) >= 65000:
        raise ValueError((len(pos),len(tris)))
    return pos,nrm,col,tris
