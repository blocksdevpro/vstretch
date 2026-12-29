"""Operator textures: no lettering, and cloth in the site's stone tones instead of black. Usage: python retint.py <Police_Male_02 folder> <out folder>"""
import sys,os,numpy as np
from PIL import Image,ImageFilter
src,out=sys.argv[1:3]; os.makedirs(out,exist_ok=True)
rng=np.random.default_rng(1)
def L(n): return np.asarray(Image.open(f"{src}/m158_{n}_color.tga").convert("RGB")).astype(float)/255
def S(a,n): Image.fromarray((a.clip(0,1)*255).round().astype("uint8")).save(f"{out}/{n}.png")
def box(h,w,x0,y0,x1,y1,soft=10):
    m=np.zeros((h,w)); m[int(y0*h/1000):int(y1*h/1000),int(x0*w/1000):int(x1*w/1000)]=1
    return np.asarray(Image.fromarray((m*255).astype("uint8")).filter(ImageFilter.GaussianBlur(soft)))[...,None]/255.
b=L("body"); h,w=b.shape[:2]
for x0,y0,x1,y1 in ((436,256,560,312),(396,424,480,466)):       # the two patches
    m=box(h,w,x0,y0,x1,y1,2); cloth=.085+rng.normal(0,.006,(h,w,1)); weave=(np.indices((h,w)).sum(0)%4<2)[...,None]*.012
    b=b*(1-m)+(cloth+weave)*np.ones(3)*m
lum=b.mean(-1,keepdims=True); sat=(b.max(-1)-b.min(-1))[...,None]
skin=np.clip((sat-.16)/.1,0,1)*(np.indices((h,w))[0]>820*h/1000)[...,None]
vest=np.maximum.reduce([box(h,w,318,0,718,745),box(h,w,686,120,1000,215)]); low=box(h,w,205,745,795,1000)
glove=np.maximum(box(h,w,0,826,240,1000,3),box(h,w,755,826,1000,1000,3))
def tone(g,c,ga=1.): return np.clip(lum,0,1)**ga*g*np.array(c)
cloth=tone(3.0,(1.06,1.0,.88),.96); kit=tone(1.75,(1.05,1.0,.9)); dark=tone(1.3,(1.04,1,.94))
a=cloth*(1-vest)+kit*vest; a=a*(1-low)+dark*low; a=a*(1-glove)+dark*glove
tip=np.clip((lum-.13)/.08,0,1)*glove
skin=np.maximum(skin,tip); S(a*(1-skin)+np.array((.075,.072,.066))*skin,"body")                               # full gloves, no bare fingertips
e=L("equipment"); S(e.mean(-1,keepdims=True)*1.7*np.array((1.05,1,.9)),"equipment")
k=L("helmet"); S(k.mean(-1,keepdims=True)*2.5*np.array((1.05,1,.88)),"helmet")
d=L("head"); hh,hw=d.shape[:2]; sat=(d.max(-1)-d.min(-1))[...,None]; keep=np.clip((sat-.1)/.1,0,1)
S(d.mean(-1,keepdims=True)*2.7*np.array((1.05,1,.92))*(1-keep)+(d*.35+d.mean(-1,keepdims=True)*np.array((1.08,.98,.9))*.35)*keep,"head")
p=L("pistol"); S(p.mean(-1,keepdims=True)*np.ones(3),"pistol")
