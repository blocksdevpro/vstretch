"""The practice opponent: Microsoft Rocketbox's Police_Male_02 (MIT), posed, holding a carbine modelled here."""
import bpy, math, os
from mathutils import Vector as V, Matrix as M, Quaternion as Q

def pbr(name, col, rough, metal=0, spec=.5, bump=0, scale=400, wear=0):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; b = nt.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal; b.inputs["Specular IOR Level"].default_value = spec
    co = nt.nodes.new("ShaderNodeTexCoord"); n = nt.nodes.new("ShaderNodeTexNoise"); n.inputs["Scale"].default_value = scale
    nt.links.new(co.outputs["Object"], n.inputs["Vector"])
    if bump:
        bp = nt.nodes.new("ShaderNodeBump"); bp.inputs["Strength"].default_value = bump; bp.inputs["Distance"].default_value = .001
        nt.links.new(n.outputs["Fac"], bp.inputs["Height"]); nt.links.new(bp.outputs["Normal"], b.inputs["Normal"])
    if wear:   # paler, shinier edges, as on handled metal
        g = nt.nodes.new("ShaderNodeNewGeometry"); be = nt.nodes.new("ShaderNodeBevel"); be.inputs["Radius"].default_value = .0025
        d = nt.nodes.new("ShaderNodeVectorMath"); d.operation = "DOT_PRODUCT"
        nt.links.new(be.outputs["Normal"], d.inputs[0]); nt.links.new(g.outputs["Normal"], d.inputs[1])
        r = nt.nodes.new("ShaderNodeMapRange"); r.inputs["From Min"].default_value = .995; r.inputs["From Max"].default_value = .86
        nt.links.new(d.outputs["Value"], r.inputs["Value"])
        mx = nt.nodes.new("ShaderNodeMix"); mx.data_type = "RGBA"; mx.inputs[6].default_value = (*col, 1); mx.inputs[7].default_value = (*[min(1, c*wear) for c in col], 1)
        nt.links.new(r.outputs["Result"], mx.inputs[0]); nt.links.new(mx.outputs[2], b.inputs["Base Color"])
    return m

def carbine():
    """Muzzle along +X, up +Z, the grip at the origin. Metres."""
    root = bpy.data.objects.new("carbine", None); bpy.context.collection.objects.link(root)
    metal = pbr("gun-metal", (.022,.021,.020), .42, .6, .5, .15, 900, 5); poly = pbr("gun-poly", (.034,.032,.029), .62, 0, .4, .35, 1500, 2.4)
    tan = pbr("gun-tan", (.20,.175,.135), .6, 0, .4, .3, 1500, 1.5); black = pbr("gun-black", (.006,.006,.006), .8)
    glass = pbr("gun-glass", (.03,.03,.035), .05, 0, 1)
    def add(o, m, bev=.0018, seg=2):
        o.data.materials.append(m); o.parent = root
        if bev:
            b = o.modifiers.new("b", "BEVEL"); b.width = bev; b.segments = seg; b.limit_method = "ANGLE"; b.angle_limit = math.radians(30)
        return o
    def box(x0,x1,y,z0,z1,m,bev=.0018):
        bpy.ops.mesh.primitive_cube_add(size=1, location=((x0+x1)/2,0,(z0+z1)/2)); o = bpy.context.object
        o.scale = (x1-x0, 2*y, z1-z0); bpy.ops.object.transform_apply(location=False, scale=True); return add(o, m, bev)
    def cyl(x0,x1,r,z,m,n=40,y=0,bev=.0012,r2=None):
        bpy.ops.mesh.primitive_cone_add(vertices=n, radius1=r, radius2=r2 or r, depth=x1-x0, location=((x0+x1)/2,y,z), rotation=(0,math.pi/2,0))
        o = bpy.context.object
        for p in o.data.polygons: p.use_smooth = len(p.vertices) == 4
        return add(o, m, bev)
    def prof(pts,y,m,bev=.003):     # a side view, given thickness
        n = len(pts); me = bpy.data.meshes.new("p")
        me.from_pydata([(x,s*y,z) for s in (-1,1) for x,z in pts], [], [tuple(range(n)), tuple(reversed(range(n,2*n)))]+[(i,i+n,(i+1)%n+n,(i+1)%n) for i in range(n)])
        me.update(); o = bpy.data.objects.new("p", me); bpy.context.collection.objects.link(o)
        import bmesh; bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
        return add(o, m, bev, 3)
    # receivers
    prof([(-.035,.036),(.19,.036),(.19,.082),(-.02,.082),(-.035,.074)], .0165, metal, .003)
    prof([(-.035,.036),(.155,.036),(.155,-.014),(.088,-.018),(.084,.004),(.020,.004),(.012,-.006),(-.024,-.006),(-.035,.012)], .0145, metal, .002)
    box(.05,.115,.0172,.052,.070,black,.001); box(.055,.110,.0178,.054,.066,metal,.001)     # ejection port and bolt
    box(-.042,-.022,.026,.073,.080,metal,.001)                                             # charging handle
    cyl(.150,.158,.004,.030,metal,20,0,0); box(.155,.162,.0155,-.012,.036,metal,.001)
    # magazine, curved forward
    pts=[]; N=9
    for i in range(N+1): a=i/N; pts.append((.090+.045*a**1.7, .0-.175*a))
    pts2=[(x+.060-.004*(k/N), z+.010*(k/N)) for k,(x,z) in enumerate(pts)]
    prof(pts+pts2[::-1], .0115, tan, .003)
    for k in range(3,9,1):
        x,z=pts[k]; box(x+.012,x+.050,.0123,z-.0012,z+.0012,tan,.0005)
    # grip and trigger
    prof([(-.018,.004),(.016,.004),(.012,-.02),(-.004,-.060),(-.016,-.100),(-.052,-.094),(-.040,-.050),(-.032,-.012)], .0135, poly, .006)
    prof([(.016,.002),(.020,-.024),(.074,-.024),(.084,-.012),(.084,-.007),(.070,-.018),(.026,-.018),(.022,.002)], .004, metal, .001)
    prof([(.040,.004),(.046,.004),(.042,-.008),(.045,-.016),(.040,-.015),(.036,-.006)], .003, metal, .001)
    # buffer tube and stock
    cyl(-.19,-.03,.0145,.056,metal)
    prof([(-.10,.074),(-.115,.080),(-.262,.080),(-.274,.074),(-.274,-.052),(-.262,-.056),(-.248,-.048),(-.225,.004),(-.120,.030),(-.10,.040)], .017, poly, .005)
    prof([(-.274,.076),(-.284,.070),(-.284,-.048),(-.274,-.052)], .016, black, .004)
    # handguard: eight sides, with slots
    cyl(.19,.445,.0275,.056,tan,8,0,.002).rotation_euler[0] = math.radians(22.5)
    for k in range(5):
        x=.225+k*.043
        for s in (-1,1):
            bpy.ops.mesh.primitive_cube_add(size=1, location=(x+.014,s*.0252,.056)); o=bpy.context.object; o.scale=(.030,.0022,.0075); bpy.ops.object.transform_apply(location=False, scale=True); add(o, black, .001)
        box(x,x+.030,.0036,.0292,.0312,black,.001)
    # top rail
    box(-.015,.44,.0085,.081,.086,metal,.001)
    for k in range(45): box(-.012+k*.010,-.0068+k*.010,.0105,.0855,.0895,metal,.0006)
    # barrel, suppressor
    cyl(.445,.50,.0085,.056,metal); cyl(.49,.655,.0185,.056,metal,48,0,.002)
    for x in (.505,.51,.515,.62,.635): cyl(x,x+.002,.0189,.056,black,48,0,0)
    cyl(.6552,.6556,.0055,.056,black,24,0,0)
    # sight: a red-dot housing, and folded iron sight
    box(.045,.115,.014,.0895,.100,metal,.002)
    prof([(.050,.100),(.112,.100),(.112,.146),(.104,.152),(.064,.152),(.050,.138)], .019, metal, .004)
    for x in (.0495,.1125):
        box(x-.0006,x+.0006,.0145,.106,.143,glass,0)
    cyl(.070,.086,.007,.126,metal,24,.0225)
    box(.385,.420,.009,.0895,.099,metal,.002)
    # light on the side of the handguard
    cyl(.35,.44,.0125,.060,metal,32,.042); cyl(.44,.452,.0155,.060,metal,32,.042); cyl(.4521,.4524,.012,.060,glass,32,.042,0); box(.37,.40,.034,.054,.066,metal,.001)
    return root

def operator(folder, fbx, yaw=0):
    before = set(bpy.data.objects)
    bpy.ops.wm.fbx_import(filepath=fbx)
    new = [o for o in bpy.data.objects if o not in before]
    arm = next(o for o in new if o.type == "ARMATURE"); body = next(o for o in new if o.type == "MESH")
    for m in body.data.materials:
        n = m.name.split("_")[1].split(".")[0]; nt = m.node_tree; b = next(x for x in nt.nodes if x.type == "BSDF_PRINCIPLED")
        for x in nt.nodes:
            if x.type == "TEX_IMAGE" and x.image:
                nm = os.path.basename(x.image.filepath or x.image.name)
                if "color" in nm and os.path.exists(f"{folder}/{n}.png"): x.image = bpy.data.images.load(os.path.abspath(f"{folder}/{n}.png"))
                else: x.image = bpy.data.images.load(os.path.join(os.path.dirname(os.path.abspath(fbx)), nm), check_existing=True)
                if "color" not in nm: x.image.colorspace_settings.name = "Non-Color"
        for k in ("Specular IOR Level","Roughness","Metallic","Specular Tint"):
            for l in list(b.inputs[k].links): nt.links.remove(l)
        b.inputs["Metallic"].default_value = 0; b.inputs["Specular IOR Level"].default_value = .35
        b.inputs["Roughness"].default_value = {"helmet":.62,"equipment":.6,"pistol":.45}.get(n,.82)
        if n in ("body","head"): b.inputs["Sheen Weight"].default_value = .12
    for p in body.data.polygons: p.use_smooth = True
    P = arm.pose.bones; W = arm.matrix_world
    up = lambda: bpy.context.view_layer.update()
    B = lambda n: P["Bip01 "+n]
    pos = lambda n: (W @ B(n).matrix).translation.copy()
    def rot(n, q, about=None):      # turn a bone, with all below it, in world space
        b = B(n); c = about or pos(n); R = M.Translation(c) @ q.to_matrix().to_4x4() @ M.Translation(-c)
        b.matrix = W.inverted() @ R @ W @ b.matrix; up()
    ax = lambda a, d: Q(V(a), math.radians(d))
    def move(n, d):
        b = B(n); b.matrix = W.inverted() @ M.Translation(V(d)) @ W @ b.matrix; up()
    def two(a, b, c, target, pole):         # bend a limb so that c reaches the target
        S, E, T = pos(a), pos(b), V(target); l1 = (E-S).length; l2 = (pos(c)-E).length
        d = T-S; L = min(d.length, (l1+l2)*.995); u = d.normalized(); T = S+u*L
        x = (l1*l1-l2*l2+L*L)/(2*L); h = math.sqrt(max(l1*l1-x*x, 0)); p = V(pole); p = (p-u*p.dot(u)).normalized(); E2 = S+u*x+p*h
        rot(a, (E-S).rotation_difference(E2-S)); rot(b, (pos(c)-pos(b)).rotation_difference(T-pos(b)))
    def hand(s, fingers, palm):             # fingers along one direction, palm towards the other
        k = (pos(f"{s} Finger2")-pos(f"{s} Hand")).normalized(); a = (pos(f"{s} Finger4")-pos(f"{s} Finger1")).normalized()
        n = k.cross(a).normalized() if s == "R" else a.cross(k).normalized()       # out of the palm
        f, q = V(fingers).normalized(), V(palm); q = (q-f*q.dot(f)).normalized()
        F = M((k, n, k.cross(n))).transposed(); G = M((f, q, f.cross(q))).transposed()
        rot(f"{s} Hand", (G @ F.inverted()).to_quaternion())
        return f, q
    def curl(s, degs, thumb):
        k = (pos(f"{s} Finger2")-pos(f"{s} Hand")).normalized(); a = (pos(f"{s} Finger4")-pos(f"{s} Finger1")).normalized()
        n = k.cross(a).normalized() if s == "R" else a.cross(k).normalized()
        axis = k.cross(n).normalized()
        for i, ds in degs.items():
            for j, d in zip(("", "1", "2"), ds): rot(f"{s} Finger{i}{j}", Q(axis, math.radians(d)))
        t = (pos(f"{s} Finger02")-pos(f"{s} Finger0")).normalized()
        for j, d in zip(("0", "01", "02"), thumb[1]): rot(f"{s} Finger{j}", Q(V(thumb[0]).normalized(), math.radians(d)))
    return dict(arm=arm, body=body, pos=pos, rot=rot, ax=ax, move=move, two=two, hand=hand, curl=curl)

def pose(folder, fbx):
    """Alert and low-ready: weight forward, muzzle down across the body, eyes on the viewer."""
    o = operator(folder, fbx); pos, rot, ax, move, two, hand, curl = (o[k] for k in ("pos","rot","ax","move","two","hand","curl"))
    lf, rf = pos("L Foot"), pos("R Foot")
    move("Pelvis", (-.01, .02, -.055)); rot("Pelvis", ax((0,0,1), -24))
    # feet: left one ahead, right one back and turned out
    two("L Thigh","L Calf","L Foot", (.135,-.17,lf.z), (.25,-1,.0)); rot("L Foot", ax((0,0,1), 4))
    two("R Thigh","R Calf","R Foot", (-.165,.20,rf.z), (-.55,-1,.0)); rot("R Foot", ax((0,0,1), -30))
    rot("Spine", ax((1,0,0), 6)); rot("Spine1", ax((1,0,0), 6)); rot("Spine2", ax((1,0,0), 5)); rot("Spine2", ax((0,0,1), 6))
    rot("L Clavicle", ax((0,1,0), 6)); rot("L Clavicle", ax((0,0,1), -10)); rot("R Clavicle", ax((0,1,0), -5))
    g = carbine(); sh = pos("R UpperArm")
    d = V((.70,-.60,-.40)).normalized(); side = d.cross(V((0,0,1))).normalized(); u = side.cross(d); roll = Q(d, math.radians(-14)); side.rotate(roll); u.rotate(roll)
    butt = sh + V((.060,-.128,-.040)); origin = butt + d*.284 - u*.012
    R = M((d, -side, u)).transposed().to_4x4(); g.matrix_world = M.Translation(origin) @ R
    at = lambda x, y, z: g.matrix_world @ V((x, y, z)); dv = lambda x, y, z: (R @ V((x, y, z))).normalized()
    two("R UpperArm","R Forearm","R Hand", at(-.085,-.020,-.022), (-1,.25,-.75))
    hand("R", dv(.92,.10,-.38), dv(.05,1,.0)); curl("R", {1:(10,18,10),2:(48,62,40),3:(52,64,42),4:(56,66,44)}, (dv(1,0,0), (-25,-15,-10)))
    two("L UpperArm","L Forearm","L Hand", at(.215,.045,.000), (.75,.1,-1))
    hand("L", dv(.80,-.25,-.05), dv(0,-.35,1)); curl("L", {1:(34,42,26),2:(38,46,30),3:(42,48,30),4:(46,48,30)}, (dv(1,0,0), (30,20,10)))
    rot("Head", ax((1,0,0), -11)); rot("Head", ax((0,0,1), 15)); rot("Neck", ax((1,0,0), -3))
    o["gun"] = g
    return o
