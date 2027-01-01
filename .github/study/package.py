"""Stage hash-pinned PE images from a local .dat or owner-authorized Drive download."""
from concurrent.futures import ThreadPoolExecutor
import csv, hashlib, os, pathlib, shutil, subprocess, sys, tempfile
from pathlib import Path
BASE=Path(__file__).resolve().parent
import json, time
ROOT=Path(os.environ['RUNNER_TEMP'])
REQUEST=json.loads((ROOT/'request.json').read_text())
MODULES={int(r['id']):r for r in REQUEST['modules']}
SIZE=REQUEST['size']
def checksum(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def download(dest):
    drive_id=REQUEST['drive_id']
    if not drive_id.replace('-','').replace('_','').isalnum():raise ValueError('Bad file ID')
    url='https://drive.usercontent.google.com/download?id='+drive_id+'&export=download&confirm=t'
    size=16*1024*1024
    with dest.open('wb') as out:
        out.truncate(SIZE)
        def get(bounds):
            for attempt in range(4):
                try:
                    fetch(bounds)
                    return
                except (subprocess.CalledProcessError,ValueError) as exc:
                    if attempt==3:raise
                    time.sleep(3*2**attempt)
        def fetch(bounds):
            a,b=bounds
            data=subprocess.check_output(['curl','--fail','--silent','--show-error','--location',
                '--retry','3','--max-time','150','--max-filesize',str(b-a),'--range',f'{a}-{b-1}',url])
            if len(data)!=b-a:raise ValueError('Range failed')
            if os.pwrite(out.fileno(),data,a)!=len(data):raise IOError('Short write')
        with ThreadPoolExecutor(3) as ex:
            for start,length,digest in REQUEST['blocks']:
                end=start+length
                list(ex.map(get,[(a,min(a+size,end)) for a in range(start,end,size)]))
                h=hashlib.sha256()
                with dest.open('rb') as src:
                    src.seek(start)
                    for a in range(start,end,size):h.update(src.read(min(size,end-a)))
                if h.hexdigest()!=digest:raise ValueError('Hash failed')
def unpack(src,folder,ids):
    z=os.environ.get('SEVENZIP') or shutil.which('7zz') or shutil.which('7z')
    if not z:raise ValueError('Install 7-Zip')
    folder.mkdir(parents=True,exist_ok=True)
    archives={r['name']:r for r in REQUEST['archive']}
    for name in sorted({MODULES[i]['cabinet'] for i in ids}):
        batch={MODULES[i]['key']:i for i in ids if MODULES[i]['cabinet']==name}
        with tempfile.TemporaryDirectory(dir=folder) as td:
            tmp=Path(td)
            entry=REQUEST['setup'] if name=='-' else name
            with (tmp/entry).open('wb') as f:subprocess.run([z,'e','-so',str(src),entry],stdout=f,check=True)
            if checksum(tmp/entry)!=archives[entry]['sha256']:raise ValueError('Entry failed')
            if name!='-':
                subprocess.run([z,'e','-y','-tCab',str(tmp/entry),'-o'+str(tmp),*batch],
                    stdout=subprocess.DEVNULL,check=True)
            for k,i in batch.items():
                if checksum(tmp/k)!=MODULES[i]['sha256']:raise ValueError('Image failed')
                os.replace(tmp/k,folder/f'{i}.pe')
            print(entry,len(batch),flush=True)
if __name__=='__main__':
    src=ROOT/'payload.7z'
    try:download(src)
    except subprocess.CalledProcessError as exc:
        print('Transport status',exc.returncode)
        raise
    unpack(src,ROOT/'images',set(MODULES))
    src.unlink()
