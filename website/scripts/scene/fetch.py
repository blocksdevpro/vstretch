"""Everything the scene is made of. Usage: python fetch.py <assets folder>
Props, surfaces and sky: polyhaven.com (CC0). The opponent: Microsoft Rocketbox (MIT)."""
import sys,os,json,urllib.request
from concurrent.futures import ThreadPoolExecutor
top=sys.argv[1]; root=f"{top}/ph"
H={"User-Agent":"Mozilla/5.0 (scene builder)"}
def get(u,f=None):
    if f and os.path.exists(f): return
    for k in range(3):
        try: b=urllib.request.urlopen(urllib.request.Request(u,headers=H),timeout=120).read(); break
        except Exception as e:
            if k==2: print("FAILED",u,e); return
    if not f: return json.loads(b)
    os.makedirs(os.path.dirname(f),exist_ok=True); open(f,"wb").write(b)
models={"2k":"old_military_crate wooden_military_crate ammo_box barrel_03 metal_jerrycan_green concrete_road_barrier_02 concrete_road_barrier covered_car large_castle_door rollershutter_door exterior_aircon_unit power_box_01 utility_box_02 cement_bag old_tyre street_lamp_02 industrial_wall_lamp wooden_barrels_01 planter_pot_clay metal_trash_can".split(),
"1k":"island_tree_02 modular_electric_cables modular_electricity_poles rollershutter_window_01 security_camera_01 planter_box_01 cardboard_box_01 modular_metal_gutter shrub_03".split()}
tex={"4k":"precast_stone_paving beige_wall_001 floor_pavement".split(),
"2k":"beige_wall_002 painted_plaster_wall patterned_clay_plaster sandstone_blocks_08 white_sandstone_blocks_02 sandstone_blocks_04 seaworn_sandstone_brick plywood weathered_planks wood_planks_grey sandy_gravel yellow_plaster".split()}
jobs=[]
def model(i,q):
    d=get(f"https://api.polyhaven.com/files/{i}")
    if not d: return
    g=d["gltf"].get(q) or d["gltf"]["1k"]; g=g["gltf"]
    j=[(g["url"],f"{root}/models/{i}/{i}.gltf")]+[(v["url"],f"{root}/models/{i}/{k}") for k,v in g["include"].items()]
    return j
def texture(i,q):
    d=get(f"https://api.polyhaven.com/files/{i}")
    if not d: return
    j=[]
    for k,n in (("Diffuse","diff"),("Rough","rough"),("nor_gl","nor"),("Displacement","disp")):
        if k in d:
            v=d[k].get(q) or d[k]["2k"]; v=v.get("jpg") or v["png"]; j.append((v["url"],f"{root}/tex/{i}/{n}{os.path.splitext(v['url'])[1]}"))
        else: print(i,"no",k)
    return j
with ThreadPoolExecutor(8) as p:
    r=[p.submit(model,i,q) for q,l in models.items() for i in l]+[p.submit(texture,i,q) for q,l in tex.items() for i in l]
    for x in r: jobs+=x.result() or []
    sky=get("https://api.polyhaven.com/files/kloofendal_48d_partly_cloudy_puresky")["hdri"]["4k"]["hdr"]["url"]; jobs.append((sky,f"{root}/sky.hdr"))
    who="Police_Male_02"; base=f"https://raw.githubusercontent.com/microsoft/Microsoft-Rocketbox/master"; there=f"{base}/Assets/Avatars/Professions/{who}"
    jobs+=[(f"{base}/LICENSE.md",f"{top}/rb/LICENSE.md"),(f"{there}/Export/{who}.fbx",f"{top}/rb/{who}/{who}.fbx")]
    jobs+=[(f"{there}/Textures/m158_{a}_{b}.tga",f"{top}/rb/{who}/m158_{a}_{b}.tga") for a in ("body","equipment","head","helmet","opacity","pistol") for b in ("color","normal","specular")]
    list(p.map(lambda j:get(*j),jobs))
print(len(jobs))
