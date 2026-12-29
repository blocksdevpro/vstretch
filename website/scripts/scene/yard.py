"""The picture on the first screen: an old stone yard and one opponent, made for this site (no game's map or art).
Usage: python yard.py <light|dark> <wide|tall|close|empty> <width> <samples> <out.exr>, with Blender's bpy module. See README.md for the models."""
import bpy, bmesh, sys, math, os, random, fnmatch
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mathutils import Vector as V
argv = sys.argv[1:]
mode, view, width, samples, out = argv[0], argv[1], int(argv[2]), int(argv[3]), os.path.abspath(argv[4])
dark, tall = mode == "dark", view == "tall"
A = os.environ.get("SCENE_ASSETS", "assets"); PH = f"{A}/ph"
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene; rnd = random.Random(7)

# ---- surfaces -------------------------------------------------------------
def stone(name, tex, size, sat=.55, val=1., tint=(1,1,1), bump=.6, dist=.02, rough=1., stain=0., mix=None, rot=0):
    """A photographed surface, projected from three sides, so many metres per tile."""
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; N, L = nt.nodes, nt.links; b = N["Principled BSDF"]
    co = N.new("ShaderNodeTexCoord"); mp = N.new("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (1/size,)*3; mp.inputs["Rotation"].default_value = (0,0,rot)
    L.new(co.outputs["Object"], mp.inputs["Vector"])
    def img(tex, n, data=True):
        f = next((f"{PH}/tex/{tex}/{n}{e}" for e in (".jpg",".png") if os.path.exists(f"{PH}/tex/{tex}/{n}{e}")), None)
        if not f: return None
        t = N.new("ShaderNodeTexImage"); t.image = bpy.data.images.load(os.path.abspath(f), check_existing=True); t.projection = "BOX"; t.projection_blend = .15
        if data: t.image.colorspace_settings.name = "Non-Color"
        L.new(mp.outputs["Vector"], t.inputs["Vector"]); return t.outputs["Color"]
    col, ro, di = img(tex,"diff",False), img(tex,"rough"), img(tex,"disp")
    h = N.new("ShaderNodeHueSaturation"); h.inputs["Saturation"].default_value = sat; h.inputs["Value"].default_value = val; L.new(col, h.inputs["Color"]); col = h.outputs["Color"]
    def mul(c, k):
        x = N.new("ShaderNodeMix"); x.data_type = "RGBA"; x.blend_type = "MULTIPLY"; x.inputs[0].default_value = 1; L.new(c, x.inputs[6])
        if isinstance(k, tuple): x.inputs[7].default_value = (*k, 1)
        else: L.new(k, x.inputs[7])
        return x.outputs[2]
    col = mul(col, tint)
    if stain:       # slow, large marks: weather, not pattern
        n = N.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = .55; n.inputs["Detail"].default_value = 7; n.inputs["Roughness"].default_value = .62
        ms = N.new("ShaderNodeMapping"); ms.inputs["Scale"].default_value = (1,1,.38); L.new(co.outputs["Object"], ms.inputs["Vector"]); L.new(ms.outputs["Vector"], n.inputs["Vector"])
        r = N.new("ShaderNodeMapRange"); r.inputs["From Min"].default_value = .3; r.inputs["From Max"].default_value = .7; r.inputs["To Min"].default_value = 1-stain; r.inputs["To Max"].default_value = 1
        L.new(n.outputs["Fac"], r.inputs["Value"]); c = N.new("ShaderNodeCombineColor"); [L.new(r.outputs["Result"], c.inputs[i]) for i in range(3)]; col = mul(col, c.outputs["Color"])
    if mix:         # blown sand lying on the stone
        t2 = img(mix, "diff", False); h2 = N.new("ShaderNodeHueSaturation"); h2.inputs["Saturation"].default_value = sat; h2.inputs["Value"].default_value = val*1.05; L.new(t2, h2.inputs["Color"])
        n = N.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = .8; n.inputs["Detail"].default_value = 9; n.inputs["Roughness"].default_value = .68; L.new(co.outputs["Object"], n.inputs["Vector"])
        r = N.new("ShaderNodeMapRange"); r.inputs["From Min"].default_value = .53; r.inputs["From Max"].default_value = .68; r.inputs["To Max"].default_value = .75; L.new(n.outputs["Fac"], r.inputs["Value"])
        x = N.new("ShaderNodeMix"); x.data_type = "RGBA"; L.new(r.outputs["Result"], x.inputs[0]); L.new(col, x.inputs[6]); L.new(h2.outputs["Color"], x.inputs[7]); col = x.outputs[2]
    L.new(col, b.inputs["Base Color"])
    if ro:
        k = N.new("ShaderNodeMath"); k.operation = "MULTIPLY"; k.inputs[1].default_value = rough; k.use_clamp = True; L.new(ro, k.inputs[0]); L.new(k.outputs[0], b.inputs["Roughness"])
    if di:
        bp = N.new("ShaderNodeBump"); bp.inputs["Strength"].default_value = bump; bp.inputs["Distance"].default_value = dist; L.new(di, bp.inputs["Height"]); L.new(bp.outputs["Normal"], b.inputs["Normal"])
    b.inputs["Specular IOR Level"].default_value = .3
    return m
def worn(m, under, where, turn=0):
    """Let one surface show through another where the plaster has fallen; `where` keeps it off the part the words need."""
    nt = m.node_tree; N, L = nt.nodes, nt.links; b = N["Principled BSDF"]; col = b.inputs["Base Color"].links[0].from_socket; bump = b.inputs["Normal"].links[0].from_node
    co = N.new("ShaderNodeTexCoord"); mp = N.new("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (1/2.0,)*3; mp.inputs["Rotation"].default_value[2] = turn; L.new(co.outputs["Object"], mp.inputs["Vector"]); o = []
    for n in ("diff","disp"):
        f = next(f"{PH}/tex/{under}/{n}{e}" for e in (".jpg",".png") if os.path.exists(f"{PH}/tex/{under}/{n}{e}")); t = N.new("ShaderNodeTexImage"); t.image = bpy.data.images.load(os.path.abspath(f), check_existing=True); t.projection = "BOX"; t.projection_blend = .15; L.new(mp.outputs["Vector"], t.inputs["Vector"]); o.append(t.outputs["Color"])
        if n == "disp": t.image.colorspace_settings.name = "Non-Color"
    h = N.new("ShaderNodeHueSaturation"); h.inputs["Saturation"].default_value = .5; h.inputs["Value"].default_value = .92; L.new(o[0], h.inputs["Color"])
    ns = N.new("ShaderNodeTexNoise"); ns.inputs["Scale"].default_value = .62; ns.inputs["Detail"].default_value = 10; ns.inputs["Roughness"].default_value = .6; L.new(co.outputs["Object"], ns.inputs["Vector"])
    # Object space of the wall: x along it, y up, z through it.
    sp = N.new("ShaderNodeSeparateXYZ"); L.new(co.outputs["Object"], sp.inputs[0]); w = None
    for axis, a, c in where:
        r = N.new("ShaderNodeMapRange"); r.interpolation_type = "SMOOTHSTEP"; r.inputs["From Min"].default_value = a; r.inputs["From Max"].default_value = c; L.new(sp.outputs[axis], r.inputs["Value"])
        if w is None: w = r.outputs["Result"]
        else: k = N.new("ShaderNodeMath"); k.operation = "MULTIPLY"; L.new(w,k.inputs[0]); L.new(r.outputs["Result"],k.inputs[1]); w = k.outputs[0]
    k = N.new("ShaderNodeMath"); k.operation = "MULTIPLY_ADD"; L.new(w,k.inputs[0]); k.inputs[1].default_value = .20; L.new(ns.outputs["Fac"],k.inputs[2])
    r = N.new("ShaderNodeMapRange"); r.inputs["From Min"].default_value = .735; r.inputs["From Max"].default_value = .748; L.new(k.outputs[0], r.inputs["Value"]); f = r.outputs["Result"]
    x = N.new("ShaderNodeMix"); x.data_type = "RGBA"; L.new(f,x.inputs[0]); L.new(col,x.inputs[6]); L.new(h.outputs["Color"],x.inputs[7]); L.new(x.outputs[2], b.inputs["Base Color"])
    iv = N.new("ShaderNodeMath"); iv.operation = "SUBTRACT"; iv.inputs[0].default_value = 1; L.new(f,iv.inputs[1])
    b1 = N.new("ShaderNodeBump"); b1.inputs["Strength"].default_value = .9; b1.inputs["Distance"].default_value = .03; L.new(iv.outputs[0], b1.inputs["Height"]); L.new(b1.outputs["Normal"], bump.inputs["Normal"])
def plain(name, c, rough=.6, metal=0, glow=0):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*c, 1); b.inputs["Roughness"].default_value = rough; b.inputs["Metallic"].default_value = metal
    if glow: b.inputs["Emission Color"].default_value = (*c, 1); b.inputs["Emission Strength"].default_value = glow
    return m

wt = (1.0,.975,.93)
plaster = stone("plaster", "beige_wall_001", 2.6, .62, 1.0, wt, .35, .01, 1, .13)
plaster2 = stone("plaster2", "patterned_clay_plaster", 2.4, .35, 1.12, (1.0,.97,.90), .5, .015, 1, .2)
ashlar = stone("ashlar", "sandstone_blocks_08", 2.4, .5, 1.05, wt, .5, .015, 1, .15)
rubble = stone("rubble", "white_sandstone_blocks_02", 2.2, .55, 1.0, wt, .8, .03, 1, .1)
cut = stone("cut", "beige_wall_002", 1.6, .55, 1.0, wt, .7, .012, 1, .12)
old = stone("old", "sandstone_blocks_04", 3.0, .45, 1.0, (1,.98,.95), .8, .03, 1, .1)
floor = stone("floor", "precast_stone_paving", 3.6, .42, 1.12, (1.0,.965,.925), .9, .03, .86, .1, "sandy_gravel")
planks = stone("planks", "weathered_planks", 1.5, .5, 1.25, (1,.96,.88), .7, .01, 1)
ply = stone("ply", "plywood", 1.7, .5, .95, (1,.96,.88), .5, .004, 1, .16)
iron = plain("iron", (.03,.028,.026), .5, .6); hole = plain("hole", (.012,.011,.01), .9); glassy = plain("glassy", (.035,.033,.03), .12)
lit = plain("lit", (1,.80,.58), .5, 0, .55 if dark else 0)

gatewall = stone("gatewall", "beige_wall_001", 2.6, .5, 1.16 if not dark else 1.0, wt, .45, .012, 1, .2)
worn(gatewall, "white_sandstone_blocks_02", [("X", .9, 1.9)] if not tall else [("Y", 3.0, 1.9)], math.pi/2)
worn(plaster2, "white_sandstone_blocks_02", [("X", -100, -99)])

# ---- building blocks --------------------------------------------------------
def fin(o, m, bev=.02, seg=2):
    o.data.materials.append(m)
    if bev: b = o.modifiers.new("b","BEVEL"); b.width = bev; b.segments = seg; b.limit_method = "ANGLE"
    return o
def box(x0,x1,y0,y1,z0,z1,m,bev=.012,rot=0):
    me = bpy.data.meshes.new("box"); hx,hy,hz = (x1-x0)/2,(y1-y0)/2,(z1-z0)/2; bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1)
    for v in bm.verts: v.co = V((v.co.x*2*hx, v.co.y*2*hy, v.co.z*2*hz))
    bm.to_mesh(me); bm.free(); o = bpy.data.objects.new("box", me); sc.collection.objects.link(o); o.location = ((x0+x1)/2,(y0+y1)/2,(z0+z1)/2); o.rotation_euler[2] = rot
    return fin(o, m, bev)
def slab(pts, y0, y1, m, bev=.02):      # an outline in x and z, given depth
    c = bpy.data.curves.new("s","CURVE"); c.dimensions = "2D"; c.fill_mode = "BOTH"
    for ring in (pts if isinstance(pts[0], list) else [pts]):
        s = c.splines.new("POLY"); s.points.add(len(ring)-1); s.use_cyclic_u = True
        for p,(x,z) in zip(s.points, ring): p.co = (x,z,0,1)
    c.extrude = (y1-y0)/2-bev; c.bevel_depth = bev; c.bevel_resolution = 2; c.offset = -bev
    o = bpy.data.objects.new("s", c); sc.collection.objects.link(o); o.rotation_euler = (math.pi/2,0,0); o.location = (0,(y0+y1)/2,0); c.materials.append(m)
    return o
def arch(w, spring, n=48, cx=0): return [(cx-w,-.2),(cx-w,spring)]+[(cx-w*math.cos(math.pi*i/n), spring+w*math.sin(math.pi*i/n)) for i in range(1,n)]+[(cx+w,spring),(cx+w,-.2)]
def surround(w, spring, y, depth=.12, ring=.30, n=13, m=cut, cx=0):
    """Dressed stones round an arch: each one its own block, none quite the same."""
    g = .006
    for i in range(n):
        a0, a1 = math.pi*i/n, math.pi*(i+1)/n; key = i == n//2; r1 = w+ring+(.09 if key else 0)
        e = g/w; pts = [(cx-r*math.cos(a), spring+r*math.sin(a)) for r,a in ((w,a0+e),(w,(a0+a1)/2),(w,a1-e),(r1,a1-e*.7),(r1,(a0+a1)/2),(r1,a0+e*.7))]
        slab(pts, y-depth-(.035 if key else 0)+rnd.uniform(-.006,.006), y+.05, m, .010)
    z, k = 0, 0
    while z < spring-.01:
        h = min(.36+rnd.uniform(-.03,.03), spring-z); h = spring-z if spring-z-h < .15 else h
        for s in (-1,1):
            L = ring+(.10 if (k+(s>0))%2 else 0)
            a,b = sorted((cx+s*w, cx+s*(w+L))); box(a,b,y-depth+rnd.uniform(-.006,.006),y+.05,z+g,z+h-g,m,.010)
        z += h; k += 1
def quoins(x, y, z1, side, m=cut, d=.035):
    z, k = .0, 0
    while z < z1-.05:
        h = .38; L = .52 if k%2 else .34
        a,b = sorted((x+side*d, x-side*L)); box(a,b,y-d,y+(.34 if k%2 else .52),z+.006,z+h-.006,m,.012); z += h; k += 1
def cable(pts, r=.012, m=iron, sag=0):
    c = bpy.data.curves.new("w","CURVE"); c.dimensions = "3D"; c.bevel_depth = r; c.bevel_resolution = 2; P = []
    for a,b in zip(pts, pts[1:]):
        for i in range(17): t = i/16; p = V(a).lerp(V(b),t); p.z -= sag*4*t*(1-t); P.append(p)
    s = c.splines.new("POLY"); s.points.add(len(P)-1)
    for q,p in zip(s.points,P): q.co = (*p,1)
    o = bpy.data.objects.new("w",c); sc.collection.objects.link(o); c.materials.append(m); return o
def window(x, y, z, w, h, lamp=False, bars=True, side=None):
    """A deep window with a stone frame, facing the viewer."""
    box(x-w/2-.09,x+w/2+.09,y-.05,y+.1,z-.10,z,cut,.01); box(x-w/2-.09,x+w/2+.09,y-.035,y+.1,z+h,z+h+.13,cut,.01)
    for s in (-1,1): a,b = sorted((x+s*w/2,x+s*(w/2+.09))); box(a,b,y-.035,y+.1,z,z+h,cut,.01)
    box(x-w/2,x+w/2,y-.004,y+.02,z,z+h,lit if (lamp and dark) else glassy,0)
    if bars:
        for i in range(1,5): cable([(x-w/2+w*i/5,y-.03,z),(x-w/2+w*i/5,y-.03,z+h)],.009)
        for j in (1,2): cable([(x-w/2,y-.03,z+h*j/3),(x+w/2,y-.03,z+h*j/3)],.007)

cache = {}
def prop(i, loc, rz=0, scale=1, names=None, sat=.55, val=1., tint=(1,1,1), rx=0, ry=0, base=True, tag=""):
    """A Poly Haven model, its colours brought towards the stone."""
    key = (i, str(names), sat, val, tint)
    if key not in cache:
        before = set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=os.path.abspath(f"{PH}/models/{i}/{i}.gltf")); new = [o for o in bpy.data.objects if o not in before]
        keep = [o for o in new if o.type == "MESH" and (not names or any(fnmatch.fnmatch(o.name.split(".")[0], n) for n in names))]
        mw = {o:o.matrix_world.copy() for o in keep}
        for o in keep: o.parent = None; o.matrix_world = mw[o]
        for o in new:
            if o not in keep: bpy.data.objects.remove(o)
        bpy.ops.object.select_all(action="DESELECT")
        for o in keep: o.select_set(True)
        bpy.context.view_layer.objects.active = keep[0]
        if len(keep) > 1: bpy.ops.object.join()
        o = bpy.context.view_layer.objects.active; bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
        bb = [V(c) for c in o.bound_box]; cx = (min(b.x for b in bb)+max(b.x for b in bb))/2; cy = (min(b.y for b in bb)+max(b.y for b in bb))/2; cz = min(b.z for b in bb)
        if base: o.data.transform(__import__("mathutils").Matrix.Translation((-cx,-cy,-cz)))
        ms = []
        for k,m in enumerate(o.data.materials):
            m = m.copy(); o.data.materials[k] = m; nt = m.node_tree; b = next((n for n in nt.nodes if n.type == "BSDF_PRINCIPLED"), None)
            if not b or not b.inputs["Base Color"].links: continue
            src = b.inputs["Base Color"].links[0].from_socket; h = nt.nodes.new("ShaderNodeHueSaturation"); h.inputs["Saturation"].default_value = sat; h.inputs["Value"].default_value = val
            x = nt.nodes.new("ShaderNodeMix"); x.data_type = "RGBA"; x.blend_type = "MULTIPLY"; x.inputs[0].default_value = 1; x.inputs[7].default_value = (*tint,1)
            nt.links.new(src,h.inputs["Color"]); nt.links.new(h.outputs["Color"],x.inputs[6]); nt.links.new(x.outputs[2],b.inputs["Base Color"])
        cache[key] = o; o.hide_render = True; o.location = (0,0,-50)
    o = cache[key].copy(); o.hide_render = False; sc.collection.objects.link(o); o.rotation_mode = "XYZ"; o.location = loc; o.rotation_euler = (rx,ry,math.radians(rz)); o.scale = (scale,)*3
    return o
def crate(x, y, z, s, rz):
    """The big wooden crate every shooter map has somewhere."""
    e = bpy.data.objects.new("crate",None); sc.collection.objects.link(e); h = s/2; t, f = .035, .115*s/1.2; parts = []
    parts.append(box(-h+t,h-t,-h+t,h-t,-h+t,h-t,ply,.002))
    for a in range(4):
        r = a*math.pi/2; R = lambda p: V((p[0]*math.cos(r)-p[1]*math.sin(r), p[0]*math.sin(r)+p[1]*math.cos(r), p[2]))
        for x0,x1,z0,z1 in ((-h,h,h-f,h),(-h,h,-h,-h+f),(-h,-h+f,-h+f+.002,h-f-.002),(h-f,h,-h+f+.002,h-f-.002)):
            o = box(x0,x1,-h-.001*a,-h+t,z0,z1,planks,.006); o.location = R(o.location); o.rotation_euler[2] = r; parts.append(o)
        L = math.hypot(s-2*f,s-2*f); o = box(-L/2+.02,L/2-.02,-h+.008,-h+t,-f*.42,f*.42,planks,.005); o.location = R(o.location); o.rotation_euler = (0,(-1 if a%2 else 1)*math.pi/4,r); parts.append(o)
    for x0,x1,y0,y1 in ((-h,h,-h,-h+f),(-h,h,h-f,h),(-h,-h+f,-h+f,h-f),(h-f,h,-h+f,h-f)): parts.append(box(x0,x1,y0,y1,h-t,h+.004,planks,.005))
    for o in parts: o.parent = e
    e.location = (x,y,z+h); e.rotation_euler[2] = math.radians(rz); return e

# ---- the gate ----------------------------------------------------------------
W, SP = 1.12, 2.05; right = 14 if tall else 3.35; top = 14
slab([[(-26,-.2),(-26,top),(right,top),(right,-.2)]+arch(W,SP)[::-1]], 4.0, 4.75, gatewall, .015)
surround(W, SP, 4.0)
def dado(x0, x1, y, h=.40):      # low, so that the small print on the wall stays clear of it
    x = x0
    while x < x1-.02:
        L = min(rnd.uniform(.70,1.15), x1-x); L = x1-x if x1-x-L < .3 else L
        box(x+.004,x+L-.004,y-.06+rnd.uniform(-.004,.004),y+.02,-.05,h,cut,.010); x += L
    box(x0,x1,y-.085,y+.02,h+.004,h+.07,cut,.014)
dado(-26,-W-.43,4.0); dado(W+.43,right-(0 if tall else .02),4.0)
if not tall: quoins(right,4.0,top,1)
box(-W-.1,W+.1,3.72,4.95,-.1,.045,cut,.012)      # worn threshold

# ---- the lane behind it ---------------------------------------------------------
box(-6,-1.95,4.75,30,0,7.5,plaster2,.02); box(1.95,3.30,4.75,9.6,0,7.0,old,.02); box(1.95,3.2,11.2,30,0,5.4,plaster2,.02)
slab([[(-3,-.2),(-3,4.6),(3.0,4.6),(3.0,-.2)]+arch(1.45,2.25)[::-1]], 14.0, 14.9, old, .015); surround(1.45,2.25,14.0,.08,.30,13)
box(-9,9,30,31,0,5.0,old,.02); window(-.75,30,2.3,.9,1.3,True); window(1.1,30,2.3,.9,1.3)
box(-.55,.55,29.95,30.1,0,2.1,planks,.01)
for y,zz in ((9.3,2.5),(18.5,2.7)): box(-1.96,-1.90,y-.45,y+.45,zz-.6,zz+.6,glassy,.01); box(-1.98,-1.86,y-.55,y+.55,zz-.72,zz-.6,cut,.01)
prop("rollershutter_door",(-1.97,11.7,0),90,1,["rollershutter_door"],.3,.75,(1,.96,.9),base=False)
prop("exterior_aircon_unit",(1.93,7.6,2.75),-90,.8,["exterior_aircon_unit"],.4,.9,base=True)
prop("planter_pot_clay",(1.62,12.0,0),20,2.0,None,.35,1.0); prop("planter_pot_clay",(1.66,12.7,0),80,1.5,None,.35,.9)
prop("metal_trash_can",(-1.55,8.7,0),70,.9,["metal_trash_can","metal_trash_can_handle*"],.4,.9)
for k,(y,z) in enumerate(((8.4,4.6),(12.2,4.9),(17.5,4.4))): cable([(-1.95,y,z),(1.95,y+.5,z-.1)],.009,iron,.28)

# ---- the yard to the right, one level up ---------------------------------------------
if not tall:
    n, rise, run, x0 = 12, .18, .33, 5.75
    for k in range(n): box(x0+k*run,x0+(k+1)*run+.03,5.0,6.25,k*rise-.02,(k+1)*rise,cut,.012); box(x0+k*run+.06,x0+(k+1)*run+.02,5.04,6.2,-.1,k*rise+.02,rubble,0)
    T = n*rise; tx = x0+n*run
    box(tx,30,4.9,14,-.1,T-.12,rubble,.015); box(tx-.05,30,4.84,14,T-.12,T,cut,.015)
    box(x0+1.2,30,6.25,14,-.1,T-.12,rubble,.015); box(x0+1.1,30,6.2,14,T-.12,T,cut,.015)
    # railing on the terrace
    for i in range(24): cable([(tx+.15+i*.42,4.98,T),(tx+.15+i*.42,4.98,T+.95)],.011)
    for z in (.95,.5): cable([(tx+.15,4.98,T+z),(30,4.98,T+z)],.016 if z>.9 else .010)
    # house on the terrace
    box(9.6,30,8.6,14,T,T+2.95,plaster2,.02); box(9.5,30,8.5,14.1,T+2.95,T+3.12,cut,.015); quoins(9.6,8.6,T+2.95,-1)
    prop("rollershutter_window_01",(12.0,8.6,T+.35),0,1,["rollershutter_window_01"],.3,.8,(1,.96,.9),base=False)
    window(14.4,8.6,T+.95,.95,1.3,True); window(17,8.6,T+.95,.95,1.3)
    prop("exterior_aircon_unit",(10.35,8.42,T+1.9),0,.85,["exterior_aircon_unit_rusted"],.4,.95)
    # house at the back
    box(3.2,9.4,15,20,0,5.6,old,.02); box(3.1,9.5,14.9,20.1,5.6,5.78,cut,.015)
    prop("large_castle_door",(5.0,14.97,0),0,1.0,None,.45,1.0,base=False); surround(1.0,1.95,15.0,.09,.28,11,cut,4.96)
    window(7.6,15,3.3,.9,1.35,True); window(5.0,15,3.75,.8,1.1)
    # farther roofs
    box(8,15,24,30,0,8.4,plaster2,.02); box(7.8,15.2,23.8,30.2,8.4,8.6,cut,.02); window(9.6,24,5.9,.9,1.4,True); window(12,24,5.9,.9,1.4)
    box(15.5,18.8,27,30.5,0,11.2,rubble,.02); box(15.3,19.0,26.8,30.7,11.2,11.5,cut,.02); window(17.1,27,8.8,.8,1.5,False,False)
    prop("modular_electricity_poles",(8.35,11.6,T),0,1,["preset_01*"],.4,.7,base=True)
    for dx in (-.6,-.25,.6): cable([(8.35+dx,11.6,T+5.75),(3.3,4.8+abs(dx),7.4+dx*.3)],.010,iron,.5); cable([(8.35+dx,11.6,T+5.75),(24,20,9.5)],.010,iron,.9)
    prop("island_tree_02",(5.35,10.6,0),40,1.28,None,.5,1.05,(1,.98,.86))
    for a in range(10):      # a low kerb round the tree
        t = a/10*2*math.pi; box(5.35+.95*math.cos(t)-.29,5.35+.95*math.cos(t)+.29,10.6+.95*math.sin(t)-.1,10.6+.95*math.sin(t)+.1,0,.3,cut,.015,t+math.pi/2)
    # cover, where a map would put it
    crate(4.75,2.35,0,1.28,-9); crate(4.62,2.42,1.285,.82,17); crate(6.02,2.95,0,.94,8)
    prop("old_military_crate",(3.55,2.35,0),24,1.0,["old_military_crate*_a"],.5,1.0); prop("old_military_crate",(3.58,2.38,.30),12,1.0,["old_military_crate*_a"],.5,1.0)
    prop("ammo_box",(3.42,2.30,.60),70,1.15,None,.5,1.3)
    prop("concrete_road_barrier_02",(8.0,1.55,0),-14,1.0,None,.55,1.0); prop("concrete_road_barrier_02",(9.75,1.95,0),-9,1.0,None,.55,.95)
    prop("barrel_03",(7.05,3.6,0),40,1.0,None,.22,.95,(1,.97,.85)); prop("barrel_03",(7.75,3.75,0),200,1.0,None,.22,.75,(1,.97,.85))
    prop("covered_car",(11.6,3.3,0),78,1.0,None,.4,1.5,(1,.96,.88))
    # left, low, under the words
    prop("concrete_road_barrier",(-4.25,.75,0),11,.92,None,.5,1.0); prop("old_tyre",(-2.95,1.15,.08),30,1.0,None,.5,1.3,rx=math.pi/2)
    prop("old_tyre",(-2.92,1.12,.245),75,1.0,None,.5,1.3,rx=math.pi/2)
    prop("wooden_military_crate",(-5.95,1.45,0),-12,1.05,None,.45,1.0)
else:
    prop("barrel_03",(-2.15,3.45,0),40,1.0,None,.22,.95,(1,.97,.85)); prop("metal_jerrycan_green",(-1.72,3.12,0),25,1.0,None,.5,1.3)
    prop("old_military_crate",(2.35,3.4,0),8,1.0,["old_military_crate*_a"],.5,1.0); prop("old_military_crate",(2.30,3.42,.30),-6,1.0,["old_military_crate*_a"],.5,1.0)
    prop("ammo_box",(2.2,3.42,.60),70,1.15,None,.5,1.3); crate(4.35,3.0,0,1.2,-8)
    prop("concrete_road_barrier",(-4.2,2.4,0),10,.92,None,.5,1.0)
# on the gate wall
prop("power_box_01",(2.55,3.94,1.42),0,1.15,["power_box_01_box"],.3,.8,(1,.97,.9),base=False) if False else prop("utility_box_02",(2.62,3.70,0),0,.86,None,.15,.95,(1,.965,.89))
cable([(2.62,3.965,.95),(2.62,3.965,3.25),(W+.62,3.965,3.42),(.16,3.965,3.62)] if not tall else [(2.62,3.965,.95),(2.62,3.965,2.52),(2.1,3.965,2.60)],.011)

# ---- ground --------------------------------------------------------------------------
me = bpy.data.meshes.new("g"); me.from_pydata([(-40,-20,0),(40,-20,0),(40,60,0),(-40,60,0)],[],[(0,1,2,3)]); g = bpy.data.objects.new("g",me); sc.collection.objects.link(g); g.data.materials.append(floor)

# ---- the opponent ----------------------------------------------------------------------
import operator_model as om
op = om.pose(f"{A}/operator", f"{A}/rb/Police_Male_02/Police_Male_02.fbx")
stand = bpy.data.objects.new("stand",None); sc.collection.objects.link(stand)
for o in (op["arm"], op["gun"]): o.parent = stand
stand.location = (-.035,.30,0)
if view == "empty":     # the same yard for the page that does not exist
    for o in (op["arm"], op["gun"], *op["arm"].children_recursive, *op["gun"].children_recursive): o.hide_render = True

# ---- light -------------------------------------------------------------------------------
w = bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True; nt = w.node_tree; N, L = nt.nodes, nt.links; bg = N["Background"]
env = N.new("ShaderNodeTexEnvironment"); env.image = bpy.data.images.load(os.path.abspath(f"{PH}/sky.hdr")); co = N.new("ShaderNodeTexCoord"); mp = N.new("ShaderNodeMapping"); mp.inputs["Rotation"].default_value[2] = math.radians(150)
L.new(co.outputs["Generated"], mp.inputs["Vector"]); L.new(mp.outputs["Vector"], env.inputs["Vector"])
h = N.new("ShaderNodeHueSaturation"); h.inputs["Saturation"].default_value = .16; L.new(env.outputs["Color"], h.inputs["Color"])
x = N.new("ShaderNodeMix"); x.data_type = "RGBA"; x.blend_type = "MULTIPLY"; x.inputs[0].default_value = 1; L.new(h.outputs["Color"], x.inputs[6]); x.inputs[7].default_value = (1,.965,.91,1); L.new(x.outputs[2], bg.inputs[0])
if dark:     # the sky lights the yard a little more than it shows
    lp = N.new("ShaderNodeLightPath"); mr = N.new("ShaderNodeMapRange"); mr.inputs["To Min"].default_value = .020; mr.inputs["To Max"].default_value = .006; L.new(lp.outputs["Is Camera Ray"], mr.inputs["Value"]); L.new(mr.outputs["Result"], bg.inputs[1])
def sun(e, elev, az, ang, c=(1,1,1)):
    l = bpy.data.lights.new("sun","SUN"); l.energy = e; l.angle = math.radians(ang); l.color = c; o = bpy.data.objects.new("sun",l); sc.collection.objects.link(o); o.rotation_euler = (math.radians(90-elev),0,math.radians(az)); return o
def lamp(loc, e, r=.06, c=(1,.84,.64), spot=None, target=None, blend=.6):
    l = bpy.data.lights.new("l","SPOT" if spot else "POINT"); l.energy = e; l.shadow_soft_size = r; l.color = c
    o = bpy.data.objects.new("l",l); sc.collection.objects.link(o); o.location = loc
    if spot: l.spot_size = math.radians(spot); l.spot_blend = blend; o.rotation_euler = (V(target)-V(loc)).to_track_quat("-Z","Y").to_euler()
    return o
# a caged lamp over the arch, in both pictures; it burns only at night
for lx, lz in ((0,3.66),) if not tall else ((-1.95,2.62),(1.95,2.62)): prop("industrial_wall_lamp",(lx,3.99,lz),0,.95,None,.4,1.0,base=False)
if dark:
    sun(.10,38,-52,1.2,(1,.97,.93))
    [lamp((lx,3.42,lz),e,.09) for lx, lz, e in (((0,3.60,70),) if not tall else ((-1.95,2.45,17),(1.95,2.45,17)))]; lamp((-3.4,-4.6,5.2),1500,.16,(1,.90,.77),44,(.1,.4,.75),1.0)
    lamp((0,11.2,4.3),170,.10); lamp((-1.2,20.5,4.0),150,.10); lamp((.5,26,3.6),120,.1)
    if not tall: lamp((5.0,14.2,3.2),110,.08); lamp((12.6,6.9,T+3.6),95,.10); lamp((7.6,6.7,3.9),45,.1)
else:
    bg.inputs[1].default_value = .5
    sun(5.6,41,-56,.7,(1,.93,.83))
    for a,b,h in ((-40,-9.6,8.2),(-9.6,-7.2,9.3),(-7.2,40,7.7)): o = box(a,b,-11.5,-7.6,0,h,plaster,0); o.visible_camera = False

# ---- camera: level, so uprights stay upright; the lens shift moves the frame instead ---------
cam = bpy.data.cameras.new("c"); co = bpy.data.objects.new("c",cam); sc.collection.objects.link(co); sc.camera = co; co.rotation_euler = (math.pi/2,0,0)
r = sc.render; cam.sensor_fit = "VERTICAL"; cam.sensor_height = 24; D = 6.6
if tall: WW,HH = width,round(width/1.25); span = 6.87; cam.shift_y = .0933
else: WW,HH = width,round(width/2.96); span = 4.545; cam.shift_x = .2; cam.shift_y = -.0624
cam.lens = 24*D/span; co.location = (0,-D,1.42); cam.dof.use_dof = True; cam.dof.focus_distance = D-.1; cam.dof.aperture_fstop = 4
r.resolution_x,r.resolution_y,r.resolution_percentage = WW,HH,100
if view == "close":     # the wide picture again, only the part with the opponent: 0.36 of its height wide, 0.48 tall
    r.use_border = r.use_crop_to_border = True; r.border_min_x, r.border_max_x = (1.272-.18)/2.96, (1.272+.18)/2.96; r.border_min_y, r.border_max_y = 1-.815, 1-.335
r.engine = "CYCLES"
pr = bpy.context.preferences.addons["cycles"].preferences; pr.compute_device_type = "OPTIX"; pr.get_devices()
for d in pr.devices: d.use = d.type == "OPTIX"
c = sc.cycles; c.device = "GPU"; c.samples = samples; c.use_denoising = True; c.denoiser = "OPENIMAGEDENOISE"; c.max_bounces = 8; c.diffuse_bounces = 5; c.transparent_max_bounces = 16; c.use_adaptive_sampling = True; c.adaptive_threshold = .006; c.sample_clamp_indirect = 6
vl = sc.view_layers[0]; vl.use_pass_mist = True; w.mist_settings.start = 9; w.mist_settings.depth = 60; w.mist_settings.falloff = "LINEAR"
im = r.image_settings
if hasattr(im, "media_type"): im.media_type = "MULTI_LAYER_IMAGE"
im.file_format = "OPEN_EXR_MULTILAYER"; im.color_depth = "16"; im.exr_codec = "ZIP"; r.filepath = out
bpy.ops.render.render(write_still=True)

from bpy_extras.object_utils import world_to_camera_view as wv
dg = bpy.context.evaluated_depsgraph_get(); e = op["body"].evaluated_get(dg); P = [wv(sc,co,e.matrix_world@v.co) for v in e.data.vertices]
dy = HH/WW; print("BODY centre %.4f of height from the middle, width %.4f" % (((min(p.x for p in P)+max(p.x for p in P))/2-(.5 if tall else 1.28/2.96))/dy, (max(p.x for p in P)-min(p.x for p in P))/dy)); print("FIG left %.4f right %.4f top %.4f feet %.4f" % (min(p.x for p in P),max(p.x for p in P),1-max(p.y for p in P),1-min(p.y for p in P)))
