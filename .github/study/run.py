"""Headless export with verified inputs, recoverable partial writes and one record per address."""
import json,os,sys,subprocess,tempfile
from pathlib import Path
from package import MODULES,BASE,checksum
from ranges import windows_ranges
def recover(file):
    seen={}
    if file.exists():
        with file.open('rb') as f:
            while True:
                pos=f.tell()
                line=f.readline()
                if not line.endswith(b'\n'):break
                row=json.loads(line)
                if row.get('c') or row['rva'] not in seen:seen[row['rva']]=(pos,bool(row.get('c')))
        tmp=file.with_suffix('.partial')
        with tmp.open('wb') as f,file.open('rb') as original:
            for pos,_ in seen.values():
                original.seek(pos)
                f.write(original.readline())
        tmp.replace(file)
    return {k for k,v in seen.items() if v[1]}
def export(inputs,out,ids,part=0,parts=1):
    out.mkdir(parents=True,exist_ok=True)
    files=[]
    for i in ids:
        src=inputs/f'{i}.pe'
        if checksum(src)!=MODULES[i]['sha256']:raise ValueError(f'Unverified image {i}')
        dest=out/f'{i}-{part}.jsonl'
        addrs=recover(dest)
        marker=dest.with_suffix('.done')
        if marker.exists() and len(addrs)==int(marker.read_text().split()[0]):continue
        dest.with_suffix('.skip').write_text(''.join(str(a)+'\n' for a in sorted(addrs)))
        (out/f'{i}.ranges').write_text(''.join(f'{a} {b}\n' for a,b in windows_ranges(src)))
        files+=['-import',str(src)]
    if not files:return
    with tempfile.TemporaryDirectory(dir=out) as project:
        cmd=[os.environ['HEADLESS'],project,'Export',*files,*(['-noanalysis'] if os.environ.get('FAST') else []),'-readOnly','-max-cpu','2',
            '-analysisTimeoutPerFile',os.environ.get('ANALYSIS_SECONDS','1800'),
            '-scriptPath',str(BASE),'-postScript','SaveC.java',str(out),str(part),str(parts),
            os.environ.get('FUNCTION_SECONDS','45')]
        rc=subprocess.run(cmd).returncode
    problems=[]
    for i in ids:
        dest=out/f'{i}-{part}.jsonl'
        count=len(recover(dest))
        marker=dest.with_suffix('.done')
        if not marker.exists() or count!=int(marker.read_text().split()[0]):problems.append(i)
    if rc or problems:raise RuntimeError(f'Exit {rc}, retry {problems}')
if __name__=='__main__':
    export(Path(sys.argv[1]).resolve(),Path(sys.argv[2]).resolve(),list(map(int,sys.argv[3:])),
           int(os.environ.get('PART','0')),int(os.environ.get('PARTS','1')))
