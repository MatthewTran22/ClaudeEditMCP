# sheet.py out.jpg cols width video t t t...
import sys,subprocess
from PIL import Image,ImageDraw
out,cols,w,vid=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4];ts=[float(x) for x in sys.argv[5:]]
h=w*9//16;S=Image.new('RGB',(cols*w,-(-len(ts)//cols)*h))
for i,t in enumerate(ts):
    r=subprocess.run(["ffmpeg","-v","error","-ss",str(t),"-i",vid,"-frames:v","1","-s",f"{w}x{h}","-f","rawvideo","-pix_fmt","rgb24","-"],capture_output=True).stdout
    if len(r)<w*h*3: continue
    im=Image.frombytes('RGB',(w,h),r);d=ImageDraw.Draw(im);d.rectangle((0,0,60,11),fill=0);d.text((2,0),f"{t:.2f}",fill='yellow')
    S.paste(im,(i%cols*w,i//cols*h))
S.save(out,quality=85)
