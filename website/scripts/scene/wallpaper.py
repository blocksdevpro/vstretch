"""The desktop behind the second section: layers of soft stone, made for this site.
Usage: python wallpaper.py <light|dark> <width> <samples> <out.exr>, with Blender's bpy module."""
import bpy, math, sys, os
mode, width, samples, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), os.path.abspath(sys.argv[4]); dark = mode == "dark"
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
def layer(i, n, base, amp, turn, wave):
    k = i/(n-1); pts = []
    for s in range(241):
        x = -10+20*s/240; pts.append((x, base+amp*math.sin(x*wave+turn)+.35*amp*math.sin(x*wave*1.9+turn*2.3)))
    c = bpy.data.curves.new("l","CURVE"); c.dimensions = "2D"; c.fill_mode = "BOTH"; c.extrude = .05; c.bevel_depth = .09; c.bevel_resolution = 6
    sp = c.splines.new("POLY"); sp.points.add(len(pts)+1)
    for p, q in zip(sp.points, [*pts, (10,-12), (-10,-12)]): p.co = (*q,0,1)
    sp.use_cyclic_u = True; o = bpy.data.objects.new("l",c); sc.collection.objects.link(o); o.location.z = i*.62
    m = bpy.data.materials.new("m"); m.use_nodes = True; b = m.node_tree.nodes["Principled BSDF"]
    lo, hi = ((.030,.027,.024),(.105,.094,.083)) if dark else ((.80,.76,.70),(.50,.455,.40)); b.inputs["Base Color"].default_value = (*[a+(e-a)*k for a, e in zip(lo, hi)],1); b.inputs["Roughness"].default_value = .62; b.inputs["Specular IOR Level"].default_value = .35
    c.materials.append(m)
N = 7
for i in range(N): layer(i, N, 3.0-i*1.12, .62+.09*i, 1.1+i*1.35, .30+.035*(i%3))
me = bpy.data.meshes.new("b"); me.from_pydata([(-20,-20,-.7),(20,-20,-.7),(20,20,-.7),(-20,20,-.7)],[],[(0,1,2,3)]); o = bpy.data.objects.new("b",me); sc.collection.objects.link(o)
m = bpy.data.materials.new("bm"); m.use_nodes = True; m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (.020,.018,.016,1) if dark else (.90,.87,.82,1); me.materials.append(m)
w = bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True; w.node_tree.nodes["Background"].inputs[0].default_value = (1,.965,.92,1); w.node_tree.nodes["Background"].inputs[1].default_value = .10 if dark else .20
def area(loc, e, size, c):
    l = bpy.data.lights.new("a","AREA"); l.energy = e; l.size = size; l.color = c; o = bpy.data.objects.new("a",l); sc.collection.objects.link(o); o.location = loc
    from mathutils import Vector as V; o.rotation_euler = (V((0,0,1))-V(loc)).to_track_quat("-Z","Y").to_euler()
area((-9,8,7), 1300 if dark else 2300, 3, (1,.90,.78)); area((9,5,12), 160 if dark else 330, 8, (1,.96,.92))
cam = bpy.data.cameras.new("c"); co = bpy.data.objects.new("c",cam); sc.collection.objects.link(co); sc.camera = co; co.location = (0,0,30); cam.type = "ORTHO"; cam.ortho_scale = 13
r = sc.render; r.resolution_x, r.resolution_y, r.resolution_percentage = width, round(width*9/16), 100; r.engine = "CYCLES"
pr = bpy.context.preferences.addons["cycles"].preferences; pr.compute_device_type = "OPTIX"; pr.get_devices()
for d in pr.devices: d.use = d.type == "OPTIX"
c = sc.cycles; c.device = "GPU"; c.samples = samples; c.use_denoising = True; c.denoiser = "OPENIMAGEDENOISE"
sc.view_layers[0].use_pass_mist = True; w.mist_settings.start = 100; w.mist_settings.depth = 200
im = r.image_settings
if hasattr(im, "media_type"): im.media_type = "MULTI_LAYER_IMAGE"
im.file_format = "OPEN_EXR_MULTILAYER"; im.color_depth = "16"; im.exr_codec = "ZIP"; r.filepath = out
bpy.ops.render.render(write_still=True)
