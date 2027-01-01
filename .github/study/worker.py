"""Keep each shard independent. Reserve time to encrypt partial output."""
import json, os, signal, subprocess, sys, time
from package import BASE, ROOT, REQUEST
from run import recover

def main():
    out=ROOT/'results'
    out.mkdir(exist_ok=True)
    incomplete=[]
    units=REQUEST['units']
    for index,(ids,k,n,fast) in enumerate(units):
        left=int(os.environ['DEADLINE'])-int(time.time())
        if left<60:
            incomplete.extend(units[index:])
            break
        env=dict(os.environ,PART=str(k),PARTS=str(n),ANALYSIS_SECONDS='300',FUNCTION_SECONDS='30')
        if fast:env['FAST']='1'
        proc=subprocess.Popen([sys.executable,str(BASE/'run.py'),str(ROOT/'images'),str(out),*map(str,ids)],
                              env=env,start_new_session=True)
        try:result=proc.wait(timeout=left)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid,signal.SIGTERM)
            try:proc.wait(timeout=20)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid,signal.SIGKILL)
                proc.wait()
            result=124
        if result:incomplete.append(units[index])
    (out/'incomplete.json').write_text(json.dumps(incomplete))
    for f in out.glob('*.jsonl'):recover(f)
    if incomplete:raise SystemExit('Unfinished units recorded in incomplete.json')
if __name__=='__main__':main()
