"""Linear render to picture: haze, exposure, a soft film curve, and the site's Stone cast."""
import numpy as np, OpenEXR
def read(p):
    C={}
    for q in OpenEXR.File(p).parts: C.update(q.channels)
    c=next(v.pixels for k,v in C.items() if "Combined" in k); m=next(v.pixels for k,v in C.items() if "Mist" in k)
    return c[...,:3].astype(np.float64), m.astype(np.float64)
S={"light":dict(ev=2.0,haze=(.66,.605,.53),amount=.30,sat=.95,lo=.0,hi=1.0,sky=(1.42,1.32,1.18),cast=(1.012,.99,.985)),"dark":dict(ev=2.6,haze=(.020,.0185,.0165),amount=.55,sat=.62,lo=.0,hi=1.,sky=(1,1,1),cast=(1,1,1))}
def curve(x):   # Hable's film curve
    a,b,c,d,e,f=.22,.30,.10,.20,.01,.30; g=lambda x:((x*(a*x+c*b)+d*e)/(x*(a*x+b)+d*f))-e/f; return g(x)/g(6.0)
def grade(p,mode,**k):
    s={**S[mode],**k}; c,m=read(p); m=np.clip(m,0,1)[...,None]; open_sky=np.clip((m-.985)/.015,0,1); m=1-np.exp(-2.2*m)
    c=c*(1-m*s["amount"])+np.array(s["haze"])*m*s["amount"]; c=c*(1+(np.array(s["sky"])-1)*open_sky)*np.array(s["cast"])
    c=np.clip(c*s["ev"],0,None); y=(c@np.array([.2126,.7152,.0722]))[...,None]; c=y+(c-y)*s["sat"]
    c=curve(np.clip(c,0,None)*1.6); c=np.clip(c,0,1); c=np.where(c<=.0031308,c*12.92,1.055*c**(1/2.4)-.055)
    return np.clip(s["lo"]+(s["hi"]-s["lo"])*c,0,1)
if __name__=="__main__":
    import sys; from PIL import Image
    for a in sys.argv[1:]:
        g=grade(a,"dark" if "dark" in a else "light"); Image.fromarray((g*255).round().astype("uint8")).save(a.replace(".exr",".png")); print(a,g.shape,g.mean((0,1)).round(3))
