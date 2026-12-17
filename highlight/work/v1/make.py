"""Builds best-of.mp4.   python make.py          everything
                         python make.py 5 13     only those moments, then joins again
                         python make.py join     only the sound mix and the join
Each moment below is one piece. Times are seconds in the original video."""
import sys, re
from concurrent.futures import ProcessPoolExecutor
from engine import *
OUT=f"{HERE}/best-of.mp4"; PARTS=f"{HERE}/work/parts"; os.makedirs(PARTS,exist_ok=True)
VOICE=-19.0; HUM=-43.0
def fr(t): return round(t*FPS)

class Beat:
    def __init__(s,n):
        s.n=n; s.len=0; s.items=[]; s.cam=[]; s.labels=[]; s.caps=[]; s.sfx=[]; s.ducks=[]; s.bw=[]; s.shakes=[]; s.alarm=[]; s.humoff=[]
        s.spin=s.custom=s.alarm_stop=None; s.win=s.wout=s.dip=s.fadein=0; s.hum=False
    # building blocks
    def add(s,k,n,**kw): s.items.append(dict(k=k,n=n,at=s.len,**kw)); s.len+=n; return s
    def clip(s,a,b,h=.02): return s.add('clip',fr(b)-fr(a),a=fr(a),h=h)
    def freeze(s,d): return s.add('freeze',fr(d))
    def black(s,d): return s.add('black',fr(d))
    def draw(s,d,f): return s.add('draw',fr(d),f=f)
    def T(s,t):   # original time -> time inside this moment
        f=t*FPS
        for i in s.items:
            if i['k']=='clip' and i['a']-.6<=f<=i['a']+i['n']+.6: return (i['at']+f-i['a'])/FPS
        raise ValueError(f"moment {s.n}: {t} is not in the cut")
    def end(s): return s.len/FPS
    def S(s,i): return s.items[i]['at']/FPS   # start of the i-th piece
    # effects
    def key(s,t,z,cx=208,cy=150,e='cut',d=0):   # be at this framing at t, moving during the d seconds before it
        w=640/z; h=360/z; s.cam.append((t,min(max(cx-w/2,0),640-w),min(max(cy-h/2,0),360-h),w,e,d)); return s
    def label(s,t0,t1,im,cx,cy,how='pop'): s.labels.append((t0,t1,im,cx,cy,how)); return s
    def cap(s,t0,t1,text,size=92): s.caps.append((t0,t1,text,size)); return s
    def snd(s,t,name,gain,hit=0): s.sfx.append((t-hit,name,gain)); return s
    def duck(s,t0,t1,g,ramp=.06): s.ducks.append((t0,t1,g,ramp)); return s

    def window(s,t):
        cur=(0,0,640)
        for (kt,x,y,w,e,d) in sorted(s.cam):
            if t>=kt-1e-6: cur=(x,y,w)
            elif d and t>kt-d: u=ease(e,(t-kt+d)/d); return tuple(a+(b-a)*u for a,b in zip(cur,(x,y,w)))
            else: break
        return cur
    def edges(s,f,i):
        if i<s.win: f=whip(f,(i+1)/(s.win+1),False)
        if i>=s.len-s.wout: f=whip(f,(i-s.len+s.wout+1)/(s.wout+1),True)
        if i>=s.len-s.dip: f=Image.blend(f,Image.new('RGB',(W,H)),(i-s.len+s.dip+1)/s.dip)
        if i<s.fadein: f=Image.blend(Image.new('RGB',(W,H)),f,(i+1)/s.fadein)
        return f
    def post(s,img,i):
        t=i/FPS; x,y,w=s.window(t); dx=dy=rot=0; sc=1
        for (t0,d,a) in s.shakes:
            if t0<=t<t0+d: q=1-(t-t0)/d; dx+=a*q*math.sin(61*(t-t0)+1); dy+=a*q*math.cos(47*(t-t0))
        if s.spin and s.spin[0]<t<s.spin[1]:
            u=(t-s.spin[0])/(s.spin[1]-s.spin[0]); v=u*u*u*(u*(u*6-15)+10); rot=2*math.pi*v; sc=1+.38*math.sin(math.pi*v)
        f=view(img,x,y,w,rot,sc,dx,dy).copy()
        if any(a<=t<b for a,b in s.bw): f=f.convert('L').convert('RGB')
        for (t0,t1,a) in s.alarm:
            if t0<=t<t1:
                k=a*(.5-.5*math.cos(2*math.pi*(t-t0)*1.7)); f=Image.composite(Image.new('RGB',(W,H),(230,20,20)),f,glow().point(lambda v:int(v*k)))
        if any(c[0]<=t<c[1] for c in s.caps): f.paste(scrim(),(0,0),scrim())
        for (t0,t1,tx,sz) in s.caps:
            if t0<=t<t1: put(f,words(tx,sz),W/2,930,.75+.25*pop((t-t0)*FPS/5+.2))
        for (t0,t1,im,cx,cy,how) in s.labels:
            if t0<=t<t1:
                u=((t-t0)*FPS+1)/8; o=min(1,((t1-t)*FPS)/4)
                if how=='pop': put(f,im,cx,cy,pop(u),o)
                elif how=='slide': put(f,im,cx+(1-ease('out',u))*900,cy,1,o)
                elif how=='rise': put(f,im,cx,cy-90*ease('out',(t-t0)/(t1-t0)),pop(u),o)
        return s.edges(f,i)
    def render(s):
        enc=subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24","-s",f"{W}x{H}","-r",str(FPS),"-i","-",
          "-vf","scale=out_color_matrix=bt709:out_range=tv","-c:v","h264_nvenc","-preset","p6","-rc","vbr","-cq","25","-b:v","0","-maxrate","24M","-bufsize","48M","-g","60","-pix_fmt","yuv420p",
          "-colorspace","bt709","-color_primaries","bt709","-color_trc","bt709",f"{PARTS}/{s.n:02d}.mp4"],stdin=subprocess.PIPE)
        last=Image.new('RGB',(W,H)); i=0
        for it in s.items:
            if it['k']=='clip':
                dec=subprocess.Popen(["ffmpeg","-v","error","-ss",f"{max(it['a']/FPS-.012,0):.4f}","-i",SRC,"-frames:v",str(it['n']),"-vf",
                  "fps=30,hqdn3d=1.2:1:3:3,scale=1920:1080:flags=lanczos,unsharp=7:7:0.7:7:7:0","-f","rawvideo","-pix_fmt","rgb24","-"],stdout=subprocess.PIPE)
            for k in range(it['n']):
                if it['k']=='clip':
                    b=dec.stdout.read(W*H*3)
                    if len(b)==W*H*3: last=Image.frombytes('RGB',(W,H),b)
                    f=s.custom(last,i,s) if s.custom else s.post(last,i)
                elif it['k']=='freeze': f=s.post(last,i)
                elif it['k']=='black': f=Image.new('RGB',(W,H))
                else: f=it['f'](k,it['n'],s)
                enc.stdin.write(f.tobytes()); i+=1
            if it['k']=='clip': dec.stdout.close(); dec.wait()
        enc.stdin.close()
        if enc.wait(): raise RuntimeError(f"moment {s.n}: video encoder failed")
    def audio(s):
        n=s.len*SPF; st=np.zeros((n+SR,2)); info=[]; t=np.arange(n+SR)/SR
        C=[it for it in s.items if it['k']=='clip']; G=[float(min(max(VOICE-voice_level(src_audio(i['a']/FPS,(i['a']+i['n'])/FPS)),-8),9)) for i in C]
        avg=sum(g*i['n'] for g,i in zip(G,C))/sum(i['n'] for i in C)
        for it,g in zip(C,G):
            h=it['h']; a,d,at=it['a']/FPS,it['n']/FPS,it['at']*SPF; pre=0 if at==0 else h
            x=src_audio(a-pre,a+d+h); g=min(max(g,avg-1.5),avg+1.5); info.append(round(g,1)); x*=db(g)
            r=int(max(pre*2,.006)*SR); q=int(2*h*SR)
            x[:r]*=np.sin(np.linspace(0,np.pi/2,r))[:,None]; x[-q:]*=np.cos(np.linspace(0,np.pi/2,q))[:,None]
            p=at-int(pre*SR); st[p:p+len(x)]+=x
        e=np.ones(len(st))
        for (t0,t1,g,r) in s.ducks: e*=1-(1-db(g))*np.interp(t,[t0-r,t0,t1,t1+r],[0,1,1,0])
        st*=e[:,None]; k=int(.03*SR); st[n-k:n]*=np.linspace(1,0,k)[:,None]
        fx=np.zeros((n+5*SR,2)); s.report=[]
        for (t0,name,g) in s.sfx:
            x=sound(name)*db(g); p=round(t0*SR)
            if p<0: x=x[-p:]; p=0
            x=x[:len(fx)-p]
            if name=='cockpit_alarm' and s.alarm_stop: x=x[:max(0,int(s.alarm_stop*SR)-p)]
            fx[p:p+len(x)]+=x; m=st[p:p+SR//4]; s.report.append(f"{name} {lev(x[:SR])-(lev(m) if len(m)>SR//10 else -99):+.0f}")
        print(f"moment {s.n:2d}  {s.end():6.2f}s  voice gain per clip {info}  effects against stream, dB: {', '.join(s.report)}",flush=True)
        return st[:n],fx   # effects may ring on into the next moment

# ---------- title card: airport split-flap board ----------
def flap_tile(c,w,h,fold,col):
    im=Image.new('RGB',(w,h),(30,32,36)); d=ImageDraw.Draw(im); d.text((w/2,h*.52),c,font=font(int(h*.86)),fill=col,anchor='mm')
    if fold<1: d.rectangle((0,h//2-int(h*.5*(1-fold)),w,h//2),fill=(52,55,60))
    d.rectangle((0,h//2-1,w,h//2+1),fill=(8,9,11)); return im
def title(k,n,s):
    f=Image.new('RGB',(W,H),(12,13,16)); d=ImageDraw.Draw(f); d.rectangle((0,0,W,130),fill=YEL)
    d.text((110,67),"DEPARTURES",font=font(84),fill=INK,anchor='lm'); L='ABCDEFGHIJKLMNOPRSTUVWXYZ0123456789'
    def row(txt,y,w,h,t0,col):
        x=(W-len(txt)*(w+8))//2
        for i,c in enumerate(txt):
            stop=t0+i*1.5; r=c if k>=stop or c==' ' else L[(k*7+i*11)%len(L)]
            f.paste(flap_tile(r,w,h,1 if k>=stop+1 or c==' ' else .5*(k%2),col),(x+i*(w+8),y))
    row("NEURO AIRLINES",400,112,190,5,(245,245,240)); row("FLIGHT 1984 HEATHROW TO TOKYO",690,50,84,6,YEL)
    return f
# ---------- moment 6: the test sheet ----------
SHEET=[("RECKLESS FLYING",4157.8),("OVERUSE OF WEAPONS",4162.75),("SUFFOCATION OF A CAPTAIN",4167.75),("POOR CUSTOMER SERVICE",4176.95),("NAPS MID-FLIGHT",4180.15),("PUSHING PASSENGERS OUT OF WINDOWS",4181.65)]
@functools.lru_cache(None)
def paper():
    im=Image.new('RGB',(W,H),(24,34,52)); d=ImageDraw.Draw(im)
    for x in range(0,W,60): d.line((x,0,x,H),fill=(29,41,62))
    for y in range(0,H,60): d.line((0,y,W,y),fill=(29,41,62))
    d.rectangle((826,52,1866,1048),fill=(10,14,22)); d.rectangle((812,38,1852,1034),fill=(244,240,228))
    d.text((872,118),"AVIATION TEST: EVIL",font=font(92),fill=INK,anchor='lm'); d.rectangle((872,178,1792,184),fill=INK)
    d.rectangle((44,134,788,866),fill=(250,250,248)); return im
@functools.lru_cache(None)
def cross():
    im=Image.new('RGBA',(90,90)); d=ImageDraw.Draw(im)
    for a in ((12,14,78,76),(76,10,14,80)): d.line(a,fill=(208,22,28,255),width=17)
    return im
def sheet(img,i,s,score=None):
    f=paper().copy(); t=i/FPS; f.paste(img.crop((288,12,1014,618)).resize((716,598),Image.LANCZOS),(58,148)); d=ImageDraw.Draw(f)
    d.text((416,806),"EXAMINED BY HER SISTER",font=font(54),fill=INK,anchor='mm')
    for j,(tx,st) in enumerate(SHEET):
        u=(t-s.T(st))*FPS; y=256+j*98
        if u>=0: d.text((992,y),tx,font=font(60),fill=INK,anchor='lm'); put(f,cross(),920,y,1+1.2*(1-ease('out',u/5)))
    if score is not None: put(f,rubber("SCORE: 42%",128),1400,915,1+1.3*(1-ease('out',score/5)))
    return s.edges(f,i)
@functools.lru_cache(None)
def still(t):
    r=subprocess.run(["ffmpeg","-v","error","-ss",str(t),"-i",SRC,"-frames:v","1","-vf","scale=1920:1080:flags=lanczos","-f","rawvideo","-pix_fmt","rgb24","-"],capture_output=True).stdout
    return Image.frombytes('RGB',(W,H),r)
def flashback(k,n,s):
    w=640/(1.37+.05*k/n); f=view(still(1517.4),min(370-w/2,640-w),2,w).convert('L').convert('RGB')
    return Image.blend(f,Image.new('RGB',(W,H),(255,255,255)),max(0,.8-.3*k))
def scored(k,n,s): return sheet(still(4183.5),s.len-n+k,s,score=k)

# ---------- the moments ----------
def build():
    B={}
    def new(n): B[n]=Beat(n); B[n].hum=2<=n<=11; return B[n]
    R=1440  # centre of the free area right of her; y 470-700 is below chat and above her captions
    D0=sign("DISTANCE TRAVELLED","0 m",70,84)
    def whoosh_in(b): b.win=5; b.snd(0,'whoosh',-13,.15)

    b=new(1).clip(7456.55,7461.53,h=.006)                                   # cold open
    b.key(0,1.36,208,0).key(b.end(),1.6,208,140,'io',b.end())
    b.cap(b.T(7456.7),b.T(7457.93),"What are the 5 steps to").cap(b.T(7457.93),b.T(7459.8),"crashing a plane?").cap(b.T(7460.0),b.end(),"Ask me in 10 minutes.")
    b.black(.4); t=b.end(); b.draw(2.3,title); b.snd(t+.02,'flaps',-12).snd(t+.95,'seatbelt_chime',-4)

    b=new(2).clip(490.3,496.95).clip(565.65,568.0).clip(568.95,571.6).clip(572.6,577.75)      # welcome, never told a lie
    b.snd(0,'ding',-9); c=b.S(2); d=b.S(3); b.key(c,1.5,208,0).key(d-.04,1.54,208,0,'lin',d-c-.04).key(d,1.64,208,0).key(b.end(),1.68,208,112,'lin',b.end()-d)
    b.cap(b.T(569.3),d,"I have never told a lie in my life.").cap(b.T(572.85),b.T(574.05),"Not a single one.")
    b.cap(b.T(574.1),b.T(575.42),"I am the most honest streamer").cap(b.T(575.42),b.T(576.42),"on this whole platform,").cap(b.T(576.42),b.end(),"I'll have you know.")
    b.label(b.T(565.9),b.T(567.95),sign("CAPTAIN NEURO","is an AI",78,58),R,570,'slide')

    b=new(3).clip(7465.33,7472.65); b.wout=5                                # fibbed a little
    b.label(b.T(7467.35),b.T(7470.6),sign("VEDAL","her creator. also a turtle.",78,58),R,560)
    b.key(b.T(7471.5),1.0).key(b.T(7471.7),1.45,208,0,'out',.2).cap(b.T(7471.55),b.end(),"...fibbed a little.",104)

    b=new(4).clip(2266.6,2269.9).clip(2274.7,2278.45); whoosh_in(b); t=b.end()   # get out and push
    b.freeze(.7).clip(2290.35,2297.75).clip(2329.65,2334.2); b.wout=5; b.humoff.append((t,t+.7))
    p=b.T(2332.2); b.key(b.T(2331.9),1.0).key(p,1.06,330,180,'out',.2).key(b.end()-.3,1.0,e='io',d=.5)
    b.shakes.append((p,.75,7)); b.snd(p+.1,'creak',-5); b.label(b.T(2333.0),b.end(),D0,R,570)

    b=new(5).clip(1480.1,1483.7).clip(1485.3,1491.5).clip(1513.2,1518.45).clip(1525.5,1529.2); whoosh_in(b)   # Evil opens the window
    b.label(.25,2.9,sign("EVIL NEURO","her sister. flying economy.",78,56),350,480)
    t=b.T(1517.85); b.snd(t,'wind',-2); b.shakes.append((t+.03,.6,5)); b.key(t,1.0).key(t+.12,1.06,370,150,'out',.12)
    k=b.T(1527.78); b.key(b.S(3),1.36,378,0).key(k+.13,1.65,382,118,'out',.18)
    b.cap(b.T(1525.6),b.T(1526.45),"Oops, sorry.").cap(b.T(1526.45),b.T(1527.6),"I just opened the window.").cap(k,b.end(),"No refunds.",112)

    b=new(6).clip(4156.2,4159.0,h=.012).clip(4162.45,4163.95,h=.012).clip(4167.45,4169.05,h=.012).clip(4176.75,4178.2,h=.012).clip(4179.75,4183.55)
    b.custom=sheet; b.wout=5                                                # the aviation test
    for _,st in SHEET: b.snd(b.T(st),'stamp',-9)
    t=b.end(); b.draw(.7,flashback).draw(1.5,scored); b.snd(t,'wind',-7).snd(t+.7,'stamp',-2)

    b=new(7).clip(4143.7,4146.5).clip(4147.6,4150.4).clip(4633.25,4643.85); whoosh_in(b)    # barrel roll
    b.key(b.S(1),1.36,208,0); b.cap(b.T(4147.8),b.T(4148.5),"$30",120).cap(b.T(4148.5),b.T(4150.35),"and I'll do it.")
    k=b.T(4149.55); b.snd(k,'cash_register',-5,.16).label(k,b.T(4150.4),sign("+ $30",None,96),R,600,'rise')
    b.key(b.S(2),1.0).key(b.T(4638.2),1.06,330,200,'io',4.7)
    b.spin=(b.T(4642.5),b.T(4643.75)); b.snd(b.T(4642.95),'whoosh',-4,.28)

    b=new(8).clip(2967.5,2977.0).clip(2977.65,2992.3); b.wout=5             # the engine is like Santa
    q=b.T(2970.6); b.duck(q,q+.62,-50,.05); b.humoff.append((q-.05,q+.67))
    b.key(b.T(2978.6),1.0).key(b.T(2983.7),1.07,330,200,'io',5.1); b.snd(b.T(2983.66),'sleigh',-13)

    b=new(9).clip(4838.0,4848.2).clip(4856.95,4861.97); whoosh_in(b)        # McDonald's fly-through
    a0=b.T(4843.6); c=b.S(1); t=b.end(); b.alarm_stop=t
    b.snd(a0,'cockpit_alarm',-17).snd(c,'cockpit_alarm',-13).snd(c+1.76,'cockpit_alarm',-11).snd(c+3.52,'cockpit_alarm',-8)
    b.alarm+=[(a0,a0+1.76,.45),(c,t,.8)]; b.key(c,1.0).key(t,1.12,320,190,'io',t-c)
    b.black(1.3); b.humoff.append((t,t+1.3)); b.snd(t+.02,'crash',1); z=b.end(); b.clip(4939.62,4946.2); b.key(z,1.0); b.wout=5
    b.label(b.T(4945.05),b.end(),sign("FRIES","secured",92,72),R,570)

    b=new(10).clip(5678.1,5692.2); b.win=5; b.snd(.02,'radio',-9).snd(b.T(5684.85),'paper',-9)   # your heading
    k=b.T(5690.45); b.key(k-.1,1.0).key(k+.1,1.45,208,0,'out',.2); b.cap(k,b.end(),"your mom's house.",112); b.snd(k,'snap_zoom_hit',-12,.15)

    b=new(11).clip(6690.45,6698.95).freeze(1.5); b.wout=5                   # still on the runway
    b.label(.5,3.4,sign("1 HOUR 51 MINUTES","into the flight",74,58),R,570,'slide'); b.humoff.append((b.T(6695.6),b.end()))
    b.label(b.T(6698.9)+.15,b.end(),D0,R,570)

    b=new(12).clip(7555.35,7564.75); whoosh_in(b); b.snd(.1,'fire',-19)     # engine on fire
    b.label(b.T(7557.75),b.T(7560.6),sign("ENGINE","found",92,72),R,570)

    b=new(13).clip(7709.85,7712.55).clip(7716.5,7732.15).clip(7734.9,7743.45); b.dip=6      # the handbrake
    k=b.T(7724.55); b.duck(b.T(7722.3),k-.05,-40,.12)
    b.key(b.T(7722.0),1.0).key(k-.06,1.1,320,190,'lin',2.4).key(k+.1,1.6,208,135,'out',.16)
    b.cap(k,b.T(7725.6),"Wait.",128).cap(b.T(7726.3),b.T(7728.6),"I forgot to take the handbrake off.").cap(b.T(7729.75),b.T(7730.45),"Hold on.").cap(b.T(7730.45),b.T(7732.13),"Let me do that real quick.")
    b.key(b.S(2),1.0); b.snd(b.T(7735.55),'clunk',0,.2).duck(b.T(7735.4),b.T(7735.9),-6); b.shakes.append((b.T(7735.55),.3,4))

    b=new(14).clip(8210.8,8221.98,h=.012).clip(8236.95,8242.75).clip(8248.6,8250.68,h=.012); t=b.end(); b.freeze(2.2); b.fadein=5; b.dip=5   # Vedal
    k=b.T(8216.95); b.snd(k,'glass',-5).snd(k+.05,'wind',-12).duck(k,k+.35,-5); b.shakes.append((k,.45,6))
    c=b.S(1); b.bw.append((c,b.end())); b.snd(c+.02,'bed_solemn_funeral',-12)
    b.key(c,1.0).key(b.T(8242.7),1.1,320,200,'io',5.7).key(b.S(2),1.36,208,0).key(b.end(),1.5,208,120,'io',2.2)
    b.label(c+.5,b.T(8242.6),sign("VEDAL","turtle",92,72),R,570); b.cap(b.T(8249.2),t+.4,"He soared too high.")
    b.snd(t+.2,'slide',-11).snd(t+1.6,'splash',-9)

    b=new(15).clip(8472.1,8476.8,h=.012).clip(8478.7,8491.0); b.fadein=4; b.dip=8; b.snd(.02,'radio',-9)      # never took off
    b.label(b.T(8485.4),b.T(8488.6),sign("DISTANCE TRAVELLED: 0 m","CRASHES: 1",60,84),R,570)
    b.key(b.T(8486.5),1.0).key(b.T(8488.3),1.1,325,200,'io',1.8)

    b=new(16).clip(9054.85,9064.15); b.fadein=6                              # Vedal is okay
    b.label(b.T(9058.3),b.T(9061.2),sign("VEDAL","fine",92,72),R,545)

    b=new(17).clip(9036.95,9042.75).freeze(1.0); t=b.end(); b.key(0,1.0).key(t,1.12,320,200,'lin',t); b.black(1.9); b.snd(t+.25,'seatbelt_chime',-5)   # last line
    return B

def work(n): build()[n].render()
def measure(f,af=""):
    e=subprocess.run(["ffmpeg","-hide_banner","-i",f,"-af",af+"ebur128=peak=true","-vn","-f","null","-"],capture_output=True,text=True).stderr[-900:]
    return float(re.findall(r"I:\s+(-?[\d.]+) LUFS",e)[-1]),float(re.findall(r"Peak:\s+(-?[\d.]+) dBFS",e)[-1])
def join(B):
    order=sorted(B); tot=sum(B[n].len for n in order)*SPF; mix=np.zeros((tot+6*SR,2)); st=np.zeros((tot,2)); hg=np.zeros(tot); p=0; tl=[]
    for n in order:
        b=B[n]; s,fx=b.audio(); st[p:p+len(s)]=s; mix[p:p+len(fx)]+=fx
        if b.hum:
            hg[p:p+len(s)]=1
            for (a,e) in b.humoff: hg[p+int(a*SR):p+int(e*SR)]=0
        tl.append((n,p/SR)); p+=len(s)
    hg=np.interp(np.arange(tot),np.arange(0,tot,480),np.convolve(hg[::480],np.ones(5)/5,'same'))
    y=mix[:tot]+st+hum(tot)*db(HUM)*hg[:,None]; raw=f"{HERE}/work/mix.wav"; write_wav(raw,y*.5); write_wav(f"{HERE}/work/stream_only.wav",st*.5)
    g=-14-measure(raw)[0]
    for _ in range(3):
        af=f"volume={g:.2f}dB,aresample=192000,alimiter=limit=0.80:attack=3:release=60:level=0,aresample=48000"; g+=-14-measure(raw,af+",")[0]
    af=re.sub(r"volume=[^,]+",f"volume={g:.2f}dB",af)
    with open(f"{HERE}/work/list.txt","w") as f: f.writelines(f"file '{PARTS}/{n:02d}.mp4'\n" for n in order)
    subprocess.run(["ffmpeg","-v","error","-y","-f","concat","-safe","0","-i",f"{HERE}/work/list.txt","-i",raw,"-map","0:v","-map","1:a","-c:v","copy","-af",af,"-c:a","aac","-b:a","256k","-ar","48000","-movflags","+faststart",OUT],check=True)
    print("starts:",' '.join(f"{n}@{t:.2f}" for n,t in tl)); print(f"length {tot/SR:.2f}s, gain into limiter {g:.1f} dB; finished file (LUFS, true peak):",measure(OUT))
if __name__=="__main__":
    B=build(); a=sys.argv[1:]; todo=[] if a==['join'] else [int(x) for x in a] or sorted(B)
    if todo:
        with ProcessPoolExecutor(5) as pool: list(pool.map(work,todo))
    join(B)
