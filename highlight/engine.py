# Drawing, camera and sound tools used by make.py. Camera positions are in the stream's own 640x360
# pixels, text positions in 1920x1080 pixels.
import subprocess, math, os, wave, functools
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
HERE=os.path.dirname(os.path.abspath(__file__)).replace('\\','/'); SRC=os.environ.get("EDITOR_TEST_VIDEO") or os.path.join(os.path.expanduser("~"),"Downloads","videoplayback.mp4").replace('\\','/')
W,H,FPS,SR=1920,1080,30,48000; SPF=SR//FPS
YEL=(255,200,38); INK=(18,18,20)
def db(d): return 10**(d/20)

# ---------- sound ----------
def src_audio(a,b):
    r=subprocess.run(["ffmpeg","-v","error","-ss",f"{a:.5f}","-t",f"{b-a:.5f}","-i",SRC,"-ac","2","-ar",str(SR),"-f","f32le","-"],capture_output=True).stdout
    x=np.frombuffer(r,np.float32).reshape(-1,2).astype(np.float64); n=round((b-a)*SR)
    return x[:n].copy() if len(x)>=n else np.pad(x,((0,n-len(x)),(0,0)))
def band(x,lo,hi):
    X=np.fft.rfft(x,axis=0); f=np.fft.rfftfreq(len(x),1/SR)
    g=1/np.sqrt(1+(lo/np.maximum(f,1))**6)/np.sqrt(1+(f/hi)**6)
    return np.fft.irfft(X*(g if x.ndim==1 else g[:,None]),len(x),axis=0)
def lev(x):  # loudest 100 ms, in dB, speech range
    m=band(x,200,8000); m=m.mean(1) if m.ndim>1 else m; n=SR//10; k=max(len(m)//n,1)
    return max(10*np.log10((m[i*n:(i+1)*n]**2).mean()+1e-12) for i in range(k))
def voice_level(x):
    m=band(x,200,8000).mean(1); n=SR//20; r=np.array([(m[i:i+n]**2).mean() for i in range(0,len(m)-n+1,n)])
    return 10*np.log10(np.sort(r)[int(len(r)*.6):].mean()+1e-12)
def read_wav(p):
    with wave.open(p) as w: return np.frombuffer(w.readframes(w.getnframes()),np.int16).reshape(-1,2)/32768.0
def write_wav(p,x):
    with wave.open(p,'wb') as w:
        w.setnchannels(2); w.setsampwidth(3); w.setframerate(SR)
        i=(np.clip(x,-1,1)*8388607).astype('<i4').reshape(-1,1); w.writeframes(i.view(np.uint8).reshape(-1,4)[:,:3].tobytes())
def T_(d): return np.arange(int(d*SR))/SR
def ex(t,tau): return np.exp(-np.maximum(t,0)/tau)*(t>=0)
def seed(s): return sum(ord(c)*31**i for i,c in enumerate(s))%2**31
def synth(name):
    R=np.random.default_rng(seed(name)); S=lambda f,t:np.sin(2*np.pi*f*t)
    def N(d): return R.standard_normal(int(d*SR))
    if name=='wind':
        t=T_(1.6); e=np.minimum(t/.08,1)*np.where(t<.25,1,ex(t-.25,.45))
        return band(N(1.6),250,2600)*e
    if name=='creak':
        t=T_(1.1); f=28+26*np.sin(np.pi*t/1.1)+6*np.sin(23*t)
        p=np.diff(np.floor(np.cumsum(f)/SR),prepend=0)*(1+.4*R.random(len(t))); out=np.zeros(len(t)+SR//4)
        k=T_(.12); ir=sum(a*S(F,k)*np.exp(-k/d) for F,a,d in((310,1,.03),(742,.9,.02),(1290,.7,.016),(2210,.4,.01)))
        for i in np.nonzero(p)[0]: out[i:i+len(ir)]+=ir*p[i]
        return out[:len(t)]*np.sin(np.pi*t/1.1).clip(0)**.5
    if name=='stamp':
        t=T_(.3); return S(1,95*t+.75*(1-np.exp(-t/.03)))*ex(t,.05)+.5*band(N(.3),600,5000)*ex(t,.012)
    if name=='radio':
        t=T_(.42); g=((t<.05)|(t>.09))*(t<.36)
        return band(N(.42),700,3200)*g*(1+.6*np.sign(S(31,t)))*(1-.5*t/.42)+.5*S(1250,t)*((t>.36)&(t<.41))
    if name=='paper':
        t=T_(1.0); e=sum(a*np.exp(-((t-c)/w)**2) for c,w,a in((.08,.05,1),(.22,.03,.5),(.4,.07,.9),(.55,.025,.6),(.75,.06,1),(.9,.03,.4)))
        return band(N(1.0),1800,9000)*e*(.5+band(N(1.0),20,90)*6).clip(0,3)
    if name=='sleigh':
        t=T_(1.3); o=0*t
        for c,a in((0,1),(.16,.5),(.32,.75)):
            for F in (4150,5230,6270,7410,8290): o+=a*S(F*(1+.004*R.random()),t)*ex(t-c,.11+.05*R.random())
        return o
    if name=='crash':
        t=T_(2.0); o=3.6*band(N(2.0),60,900)*ex(t,.35)+1.5*band(N(2.0),900,7000)*ex(t,.16)+1.5*S(48,t)*ex(t,.4)
        for c in (.18,.31,.47,.7,.98):
            for F in R.uniform(500,3800,6): o+=.16*S(F,t)*ex(t-c,.07)
        return o
    if name=='fire':
        n=10*SR; o=band(N(10.),80,500)*.5
        for i in R.integers(0,n-600,260): o[i:i+480]+=R.uniform(.2,2.2)**1.5*R.standard_normal(480)*np.exp(-np.arange(480)/72)
        return band(o,80,7000)
    if name=='clunk':
        t=T_(.6); o=0*t
        for c,a in((0,.35),(.06,.35),(.12,.4),(.2,1.4)):
            o+=a*(1.2*band(N(.6),500,4000)*ex(t-c,.008)+sum(S(F,t-c)*ex(t-c,d)*g for F,d,g in((82,.07,1.2),(415,.04,.5),(980,.03,.3),(1730,.02,.2))))
        return o
    if name=='glass':
        t=T_(1.2); o=1.6*band(N(1.2),1800,11000)*ex(t,.045)
        for _ in range(46): o+=R.uniform(.05,.3)*S(R.uniform(2300,9500),t)*ex(t-R.exponential(.16),R.uniform(.02,.09))
        return o
    if name=='slide':
        t=T_(1.35); p=np.cumsum(1750*(430/1750)**(t/1.35)*(1+.012*S(6.5,t)))/SR
        return (S(1,p)+.12*S(2,p)+.03*band(N(1.35),800,3000))*np.minimum(t/.04,1)*np.minimum((1.35-t)/.05,1)*(1-.6*t/1.35)
    if name=='splash':
        t=T_(.8); o=band(N(.8),350,5000)*(ex(t,.06)+.5*ex(t-.09,.16))
        for c in (.2,.3,.37,.47): o+=.35*S(1,500*(t-c)+1500*(t-c)**2)*ex(t-c,.03)
        return o
    if name=='flaps':
        t=T_(1.15); o=0*t
        for c in np.arange(0,1.1,.034): o+=band(N(1.15),1500,6000)*ex(t-c-.008*R.random(),.004)*(1-.5*c)
        return o
    raise KeyError(name)
@functools.lru_cache(None)
def sound(name):  # a file from the kit if there is one, else made here; all matched to the same loudest level
    p=f"{HERE}/sounds/{name}.wav"
    x=read_wav(p) if os.path.exists(p) else np.repeat(synth(name)[:,None],2,1)
    if name=='bed_solemn_funeral':   # only its first chords
        s=np.argmax(np.abs(x).max(1)>.02); n=int(9*SR); x=x[s:s+n]*np.interp(np.arange(n)/n,[0,.85,1],[1,1,0])[:,None]
    return x*db(-14-lev(x))
def hum(n):
    x=np.random.default_rng(3).standard_normal((n,2)); x[:,1]=x[:,0]*.8+x[:,1]*.6
    out=band(x,45,170)+.25*band(x,170,420); return out/np.sqrt((out**2).mean())

# ---------- easing ----------
def ease(k,u):
    u=min(max(u,0),1)
    return {'cut':float(u>=1),'lin':u,'io':u*u*(3-2*u),'out':1-(1-u)**3,'in':u**3}[k]
def pop(u):  # grows with a small overshoot
    u=min(max(u,0),1); return 1+2.2*(u-1)**3+1.2*(u-1)**2
# ---------- text ----------
@functools.lru_cache(None)
def font(size):
    f=ImageFont.truetype(os.path.join(os.environ.get("WINDIR","C:/Windows"),"Fonts","bahnschrift.ttf"),size); f.set_variation_by_name('Bold Condensed'); return f
@functools.lru_cache(None)
def sign(top,sub=None,size=74,sub_size=46):  # airport sign: yellow plate, black strip below
    f,g=font(size),font(sub_size); wd=int(max(f.getlength(top),g.getlength(sub) if sub else 0)+64)
    h1=int(size*1.28); h2=int(sub_size*1.4) if sub else 0; m=24
    im=Image.new('RGBA',(wd+2*m,h1+h2+2*m)); ImageDraw.Draw(im).rounded_rectangle((m+4,m+8,m+wd+4,m+h1+h2+8),12,fill=(0,0,0,150))
    im=im.filter(ImageFilter.GaussianBlur(7)); d=ImageDraw.Draw(im)
    d.rounded_rectangle((m,m,m+wd,m+h1+h2),12,fill=INK+(255,)); d.rounded_rectangle((m,m,m+wd,m+h1),12,fill=YEL+(255,))
    if sub: d.rectangle((m,m+h1-12,m+wd,m+h1),fill=YEL+(255,)); d.text((m+32,m+h1+h2/2),sub,font=g,fill=(255,255,255),anchor='lm')
    d.text((m+32,m+h1/2+2),top,font=f,fill=INK,anchor='lm'); return im
@functools.lru_cache(None)
def plaque(top,sub):  # memorial: white on black, thin white frame
    f,g=font(92),font(60); wd=int(max(f.getlength(top),g.getlength(sub))+120); im=Image.new('RGBA',(wd,230)); d=ImageDraw.Draw(im)
    d.rectangle((0,0,wd-1,229),fill=(8,8,8,255)); d.rectangle((10,10,wd-11,219),outline=(235,235,235),width=3)
    d.text((wd/2,78),top,font=f,fill=(245,245,245),anchor='mm'); d.text((wd/2,166),sub,font=g,fill=(200,200,200),anchor='mm'); return im
@functools.lru_cache(None)
def words(text,size=92):
    f=font(size); w=int(f.getlength(text))+60; im=Image.new('RGBA',(w,int(size*1.5)))
    ImageDraw.Draw(im).text((w/2,size*.75),text,font=f,fill=(255,255,255),anchor='mm',stroke_width=9,stroke_fill=INK); return im
@functools.lru_cache(None)
def rubber(text,size=150,tilt=9,col=(200,24,30)):
    f=font(size); w=int(f.getlength(text))+70; h=int(size*1.2); im=Image.new('RGBA',(w+20,h+20)); d=ImageDraw.Draw(im)
    d.rounded_rectangle((8,8,w+10,h+10),16,fill=(244,240,228,255),outline=col+(255,),width=11); d.text((w/2+9,h/2+12),text,font=f,fill=col+(255,),anchor='mm')
    return im.rotate(tilt,Image.BICUBIC,expand=True)
def put(fr,im,cx,cy,scale=1.0,alpha=1.0):
    if scale<=.02 or alpha<=.01: return
    if abs(scale-1)>.002: im=im.resize((max(1,round(im.width*scale)),max(1,round(im.height*scale))),Image.BICUBIC)
    if alpha<.99: im=im.copy(); im.putalpha(im.getchannel('A').point(lambda v:int(v*alpha)))
    x,y=round(cx-im.width/2),round(cy-im.height/2)
    if x>=W or y>=H or x+im.width<=0 or y+im.height<=0: return
    b=im.crop((max(0,-x),max(0,-y),min(im.width,W-x),min(im.height,H-y))); fr.paste(b,(max(x,0),max(y,0)),b)
@functools.lru_cache(None)
def scrim():
    a=np.zeros((H,W),np.uint8); a[640:]=(np.linspace(0,1,440)[:,None]**.8*175).astype(np.uint8)
    im=Image.new('RGBA',(W,H),(8,10,16,0)); im.putalpha(Image.fromarray(a)); return im
@functools.lru_cache(None)
def glow():
    y,x=np.mgrid[0:H,0:W]; d=np.minimum(np.minimum(x,W-x)/420,np.minimum(y,H-y)/300).clip(0,1); return Image.fromarray(((1-d)**2*255).astype(np.uint8))

# ---------- picture ----------
def clean(a,top=212):  # paint out the stream's burnt-in white captions from the picture around them (360p frame)
    r=a[top:].astype(np.float32); h=len(r); mn=r.min(2)
    core=Image.fromarray((((mn>205)&(r.max(2)-mn<40))*255).astype(np.uint8))
    m=np.asarray(core.filter(ImageFilter.MaxFilter(9)).filter(ImageFilter.GaussianBlur(1.2)),np.float32)/255
    k=1-np.minimum(m*1.3,1); P=(h+64,704); f2=np.fft.fftfreq(P[0])[:,None]**2+np.fft.rfftfreq(P[1])[None]**2
    G=sum(w*np.exp(-2*np.pi**2*s*s*f2) for s,w in((3,1),(8,.05),(22,.003)))
    den,*num=[np.fft.irfft2(np.fft.rfft2(x,P)*G,P)[:h,:640] for x in [k]+[r[...,c]*k for c in range(3)]]
    fill=np.stack(num,2)/(den[...,None]+1e-5); o=a.copy(); k=k[...,None]
    o[top:]=np.clip(r*k+fill*(1-k),0,255).astype(np.uint8); return o
def big(a,top):  # 360p frame -> clean 1080p picture
    im=Image.fromarray(clean(a,top) if top else a).resize((W,H),Image.LANCZOS)
    return im.filter(ImageFilter.UnsharpMask(2,70,0))
def view(img,x0,y0,w,rot=0,sc=1.0,dx=0,dy=0):  # show a window of the 640x360 stream, at exact part-pixels so it never jitters
    if not(rot or dx or dy) and sc==1 and abs(w-640)<.01: return img
    k=w/640; x0*=3; y0*=3
    if rot or dx or dy or sc!=1:   # edges are mirrored, so no black corners
        P=620; img=Image.fromarray(np.pad(np.asarray(img),((P,P),(P,P),(0,0)),mode='reflect'))
        c,s=math.cos(rot)*k/sc,math.sin(rot)*k/sc; mx,my=x0+W*k/2+dx+P,y0+H*k/2+dy+P
        return img.transform((W,H),Image.AFFINE,(c,s,mx-c*W/2-s*H/2,-s,c,my+s*W/2-c*H/2),Image.BICUBIC)
    return img.transform((W,H),Image.AFFINE,(k,0,x0,0,k,y0),Image.BICUBIC)
def whip(fr,u,out):  # picture flies sideways with blur
    s=int((u**2.2 if out else -(1-u)**2.2)*W*.55); a=np.asarray(fr)
    n=max(1,abs(s)//2); x=W+s-n//2   # true blur: average of n neighbours, from a running sum
    a=np.cumsum(np.concatenate([a[:,::-1],a,a[:,::-1]],1).astype(np.int32),1)
    return Image.fromarray(((a[:,x+n:x+n+W]-a[:,x:x+W])//n).astype(np.uint8))
