"""Optional local shot tools. Run with Python 3.10+, NumPy, OpenCV and FFmpeg."""
import argparse
import json
import math
from pathlib import Path
import subprocess as sp
import tempfile
import cv2 as cv
import numpy as np

cv.setNumThreads(2)


def box(value):
    x, y, w, h = map(float, value.split(","))
    if min(x, y) < 0 or min(w, h) <= 0 or x+w > 1 or y+h > 1:
        raise argparse.ArgumentTypeError("Use normalized x,y,width,height")
    return x, y, w, h


def pixels(frame, rect):
    h, w = frame.shape[:2]
    x, y, a, b = rect
    return round(x*w), round(y*h), round(a*w), round(b*h)


def corners(frame, rect):
    x, y, w, h = pixels(frame, rect)
    return np.float32([[x,y],[x+w,y],[x+w,y+h],[x,y+h]])


def points(frame, quad):
    mask = np.zeros(frame.shape, np.uint8)
    cv.fillConvexPoly(mask, np.int32(quad), 255)
    pts = cv.goodFeaturesToTrack(frame, maxCorners=180, qualityLevel=.012, minDistance=5, mask=mask)
    if pts is None or len(pts) < 8:
        raise ValueError("Choose a larger, textured surface")
    return pts


def follow(prev, cur, pts, quad):
    opts = dict(winSize=(21,21), maxLevel=3)
    dst, ok, _ = cv.calcOpticalFlowPyrLK(prev, cur, pts, None, **opts)
    back, good, _ = cv.calcOpticalFlowPyrLK(cur, prev, dst, None, **opts)
    valid = ((ok*good).ravel() == 1) & (np.linalg.norm(pts-back, axis=2).ravel() < 1.5)
    if valid.sum() < 6:
        raise ValueError("Track lost. Split the shot at this point and reseed.")
    transform, inside = cv.findHomography(pts[valid], dst[valid], cv.RANSAC, 2.25)
    if transform is None or inside.sum() < 6 or inside.mean() < .55:
        raise ValueError("Unreliable perspective solve")
    q = cv.perspectiveTransform(quad[None], transform)[0]
    ratio = cv.contourArea(q)/max(cv.contourArea(quad),1)
    if not cv.isContourConvex(q) or not .55 < ratio < 1.8:
        raise ValueError("Implausible perspective change")
    return q, dst[valid][inside.ravel() == 1], float(inside.mean())


def matte(frame, rect, previous):
    h, w = frame.shape[:2]
    small = cv.resize(frame, (min(480,w),max(1,round(min(480,w)*h/w))))
    gray = cv.cvtColor(small,cv.COLOR_BGR2GRAY)
    if previous is None:
        mask = np.zeros(gray.shape,np.uint8)
        method = cv.GC_INIT_WITH_RECT
    else:
        old, prev = previous
        flow = cv.calcOpticalFlowFarneback(gray,old,None,.5,3,19,3,5,1.1,0)
        yy, xx = np.indices(gray.shape,np.float32)
        seed = cv.remap(prev,xx+flow[:,:,0],yy+flow[:,:,1],cv.INTER_NEAREST)
        mask = np.full(gray.shape,cv.GC_PR_BGD,np.uint8)
        mask[seed>0] = cv.GC_PR_FGD
        mask[cv.erode(seed,np.ones((7,7),np.uint8))>0] = cv.GC_FGD
        mask[cv.dilate(seed,np.ones((19,19),np.uint8))==0] = cv.GC_BGD
        method = cv.GC_INIT_WITH_MASK
    cv.grabCut(small,mask,pixels(small,rect),None,None,3 if previous is None else 1,method)
    binary = np.uint8((mask&1)*255)
    if binary.mean()<.1 or binary.mean()>254:
        raise ValueError("Empty or full matte. Choose a tighter initial rectangle.")
    alpha = cv.GaussianBlur(cv.resize(binary,(w,h)),(5,5),.9)
    fg = cv.cvtColor(frame,cv.COLOR_BGR2BGRA)
    fg[:,:,3] = alpha
    return fg,(gray,binary)


def tween(a,b,k):
    # Bidirectional dense flow between adjacent frames, with a hard cut guard.
    if cv.absdiff(a,b).mean()>44:
        return a
    args=(None,.5,3,19,3,5,1.1,0)
    ga,gb=(cv.cvtColor(f,cv.COLOR_BGR2GRAY) for f in (a,b))
    ab=cv.calcOpticalFlowFarneback(ga,gb,*args)
    ba=cv.calcOpticalFlowFarneback(gb,ga,*args)
    yy,xx=np.indices(ga.shape,np.float32)
    def warp(f,flow,fraction):
        return cv.remap(f,xx-flow[:,:,0]*fraction,yy-flow[:,:,1]*fraction,cv.INTER_LINEAR,borderMode=cv.BORDER_REFLECT)
    return cv.addWeighted(warp(a,ab,k),1-k,warp(b,ba,1-k),k,0)


def analyze_text(frame, tick):
    # Use the local Tesseract installation. Retain boxes and color samples for caller review.
    ok,src=cv.imencode(".png",frame)
    if not ok:
        raise ValueError("Cannot encode OCR frame")
    rows=sp.check_output(["tesseract","stdin","stdout","--psm","11","tsv"],input=src.tobytes()).decode().splitlines()
    words=[]
    for line in rows[1:]:
        s=line.split("\t")
        if len(s)!=12 or not s[-1].strip() or float(s[-2])<55:
            continue
        x,y,w,h=map(int,s[6:10])
        patch=frame[y:y+h,x:x+w]
        rgb=patch[:,:,::-1].reshape(-1,3).astype(float)
        bg=np.median(rgb,axis=0)
        color=rgb[np.argmax(np.linalg.norm(rgb-bg,axis=1))]
        words.append(dict(text=s[-1],xywh=[x,y,w,h],ink_rgb=color.astype(int).tolist(),confidence=float(s[-2])))
    return dict(tick=tick,words=words)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",choices=["track","matte","interpolate","text","camera"])
    p.add_argument("source",type=Path)
    p.add_argument("output",type=Path)
    p.add_argument("--box",type=box)
    p.add_argument("--clip")
    p.add_argument("--count",type=int,default=300)
    p.add_argument("--step",type=int,default=10)
    p.add_argument("--ffmpeg",default="ffmpeg")
    a=p.parse_args()
    if not 1<=a.count<=16384 or a.step<1 or not a.source.is_file() or a.output.exists():
        p.error("Choose a local input, a new output, a positive step and 1–16384 frames")
    if a.command in ["track","matte"] and not a.box:
        p.error("--box x,y,width,height is required")
    cap=cv.VideoCapture(str(a.source.resolve()))
    fps=cap.get(cv.CAP_PROP_FPS)
    if not 1<=fps<=240:
        p.error("Use a constant-frame-rate shot")
    state=last=None
    keys=[]
    writer=None
    with tempfile.TemporaryDirectory(dir=a.output.parent) as folder:
        movie=Path(folder)/"out.mov"
        try:
            for i in range(a.count):
                ok,f=cap.read()
                if not ok:
                    break
                h,w=f.shape[:2]
                tick=round(i*240000/fps)
                if a.command in ("track","camera"):
                    gray=cv.cvtColor(f,cv.COLOR_BGR2GRAY)
                    if i==0:
                        q=corners(f,a.box or (0,0,1,1))
                        orig=q.copy()
                        pts=points(gray,q)
                        quality=1.
                    else:
                        q,pts,quality=follow(last,gray,pts,q)
                        if len(pts)<20 or i%15==0:
                            pts=points(gray,q)
                    last=gray
                    if a.command=="track":
                        keys.append(dict(tick=tick,corners=(q/[w,h]).round(8).tolist()))
                    else:
                        v=q[1]-q[0]
                        keys.append(dict(tick=tick,xy=(q-orig).mean(axis=0).tolist(),scale=float(np.linalg.norm(v)/np.linalg.norm(orig[1]-orig[0])),angle=math.degrees(math.atan2(v[1],v[0])),inlier_fraction=quality))
                    continue
                if a.command=="text":
                    if i%a.step==0:
                        keys.append(analyze_text(f,tick))
                    continue
                if writer is None:
                    rate=fps if a.command=="matte" else fps*2
                    writer=sp.Popen([a.ffmpeg,"-v","error","-n","-f","rawvideo","-pix_fmt","bgra" if a.command=="matte" else "bgr24","-s",f"{w}x{h}","-r",str(rate),"-i","-","-an","-c:v","qtrle","-pix_fmt","argb" if a.command=="matte" else "rgb24","-threads","2",str(movie)],stdin=sp.PIPE)
                if a.command=="matte":
                    fg,state=matte(f,a.box,state)
                    writer.stdin.write(fg.tobytes())
                else:
                    if last is not None:
                        writer.stdin.write(tween(last,f,.5).tobytes())
                    writer.stdin.write(f.tobytes())
                    last=f
        finally:
            cap.release()
            if writer:
                writer.stdin.close()
                if writer.wait():
                    raise RuntimeError("Encoding failed")
        if writer:
            with a.output.open("xb") as dest:
                import shutil
                with movie.open("rb") as src:
                    shutil.copyfileobj(src,dest)
        else:
            if not keys:
                raise ValueError("Empty input")
            if a.command=="track":
                result={"keys":keys}
                if a.clip:
                    result=[dict(op="set_surface",id=a.clip,surface=result)]
            else:
                result=keys
            with a.output.open("x") as dest:
                json.dump(result,dest,indent=2,allow_nan=False)


if __name__=="__main__":
    main()
