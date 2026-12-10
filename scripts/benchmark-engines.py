"""Isolated standalone-engine comparison on the original offline fixture.

Uses only localhost, fresh disposable profiles and standard browser capabilities.
Never passes no-sandbox/security-disabling flags. It is not a Rune embedding or
security certification. Engine binaries remain outside application dependencies.
"""
import argparse, ctypes, functools, http.server, json, pathlib, shutil, statistics
import subprocess, threading, time, uuid

ROOT = pathlib.Path(__file__).resolve().parents[1]
USER32=ctypes.windll.user32
USER32.GetWindowThreadProcessId.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_ulong)]
USER32.IsWindowVisible.argtypes=[ctypes.c_void_p]
USER32.ShowWindow.argtypes=[ctypes.c_void_p,ctypes.c_int]
USER32.SetWindowPos.argtypes=[ctypes.c_void_p,ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_uint]
USER32.SetForegroundWindow.argtypes=[ctypes.c_void_p]
USER32.PostMessageW.argtypes=[ctypes.c_void_p,ctypes.c_uint,ctypes.c_size_t,ctypes.c_ssize_t]
JS = r"""<script>
document.addEventListener('DOMContentLoaded',async()=>{
 try {
 await document.fonts.ready;
 await Promise.all([...document.images].map(i=>i.decode().catch(()=>{})));
 const first=await new Promise(requestAnimationFrame), frames=[],mutations=[];
 let last=first;for(let i=0;i<40;i++){let t=await new Promise(requestAnimationFrame);frames.push(t-last);last=t;}
 const h=document.getElementById('headline');
 for(let i=0;i<30;i++){let t=performance.now();h.textContent='Coastal benchmark '+i;h.style.color=i%2?'#123456':'#24685e';h.getBoundingClientRect();mutations.push(performance.now()-t);await new Promise(requestAnimationFrame);}
 const result={userAgent:navigator.userAgent,firstRafEpochMs:performance.timeOrigin+first,navigation:performance.getEntriesByType('navigation').map(n=>({domContentLoadedMs:n.domContentLoadedEventEnd,responseEndMs:n.responseEnd})),framesMs:frames,mutationLayoutMs:mutations,viewport:[innerWidth,innerHeight],title:document.title,bodyColor:getComputedStyle(document.body).color,image:document.querySelector('img').naturalWidth,rowspan:document.querySelector('[rowspan]').rowSpan,colspan:document.querySelector('[colspan]').colSpan,videoControls:document.querySelector('video').controls,liveScript:document.getElementById('live-status').textContent,grid:CSS.supports('display','grid'),flex:CSS.supports('display','flex'),secureContext:isSecureContext};
 await fetch('/__result/TOKEN',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(result)});
 }catch(e){await fetch('/__result/TOKEN',{method:'POST',body:JSON.stringify({error:String(e)})});}
});</script>"""

def summary(values):
    values=sorted(values)
    return {'n':len(values),'p50':statistics.median(values),'p95':values[min(len(values)-1,int(len(values)*.95))],'max':max(values)}

def run(engine, exe, repeat):
    out=ROOT/'experimental/rune/artifacts/engines'/engine
    out.mkdir(parents=True,exist_ok=True)
    results=[]
    for number in range(repeat):
        site=out/('site-'+uuid.uuid4().hex)
        shutil.copytree(ROOT/'tests/fixtures/igcse-site',site)
        token=uuid.uuid4().hex
        html=(site/'index.html').read_text(encoding='utf-8')
        (site/'benchmark.html').write_text(html.replace('</body>',JS.replace('TOKEN',token)+'</body>'),encoding='utf-8')
        received=[]
        class Handler(http.server.SimpleHTTPRequestHandler):
            def log_message(self,*args): pass
            def do_POST(self):
                if self.path!='/__result/'+token:
                    self.send_error(403);return
                count=int(self.headers.get('Content-Length','0'))
                if not 0<count<1000000:self.send_error(413);return
                received.append(json.loads(self.rfile.read(count)))
                self.send_response(200);self.end_headers()
        server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(Handler,directory=str(site)))
        threading.Thread(target=server.serve_forever,daemon=True).start()
        url=f'http://127.0.0.1:{server.server_port}/benchmark.html'
        args=[str(exe)]
        if engine=='cef':args += ['--url='+url,'--cache-path='+str(site/'browser-profile'),'--window-size=1040,820']
        elif engine=='servo':args += ['--multiprocess','--sandbox',url]
        started=time.time()
        with (out/f'run-{number}.stdout.log').open('wb') as stdout,(out/f'run-{number}.stderr.log').open('wb') as stderr:
            process=subprocess.Popen(args,stdout=stdout,stderr=stderr,cwd=exe.parent)
            try:
                deadline=time.monotonic()+60
                shown=False
                callback=ctypes.WINFUNCTYPE(ctypes.c_bool,ctypes.c_void_p,ctypes.c_void_p)
                def present(hwnd,_):
                    nonlocal shown
                    pid=ctypes.c_ulong();ctypes.windll.user32.GetWindowThreadProcessId(hwnd,ctypes.byref(pid))
                    if pid.value==process.pid and ctypes.windll.user32.IsWindowVisible(hwnd):
                        ctypes.windll.user32.ShowWindow(hwnd,9)
                        ctypes.windll.user32.SetWindowPos(hwnd,ctypes.c_void_p(-1),0,0,1040,820,0x0040)
                        ctypes.windll.user32.SetForegroundWindow(hwnd);shown=True
                    return True
                while not received and process.poll() is None and time.monotonic()<deadline:
                    if not shown:ctypes.windll.user32.EnumWindows(callback(present),0)
                    time.sleep(.05)
                if not received:
                    result={'error':'No benchmark response','exitCode':process.poll(),'elapsedMs':(time.time()-started)*1000,'arguments':args}
                else:
                    result=received[0]
                    if 'firstRafEpochMs' in result:result['processToFirstReadyRafMs']=result['firstRafEpochMs']-started*1000
                    if result.get('framesMs'):result['framesSummary']=summary(result['framesMs'])
                    if result.get('mutationLayoutMs'):result['mutationSummary']=summary(result['mutationLayoutMs'])
                    result['arguments']=args
                    metadata=subprocess.run(['powershell.exe','-NoProfile','-File',str(ROOT/'scripts/capture-engine.ps1'),'-ProcessId',str(process.pid),'-Output',str(out/f'run-{number}.png')],capture_output=True,text=True)
                    if metadata.returncode==0:result['processSample']=json.loads(metadata.stdout)
                    else:result['captureError']=metadata.stderr
                (out/f'run-{number}.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
                results.append(result)
                print(engine,number,json.dumps({k:v for k,v in result.items() if k not in ('arguments','framesMs','mutationLayoutMs')}),flush=True)
            finally:
                # Close only this owned clean benchmark window; no user browser or
                # personal profile is touched. Terminate on timeout after WM_CLOSE.
                callback=ctypes.WINFUNCTYPE(ctypes.c_bool,ctypes.c_void_p,ctypes.c_void_p)
                def close_window(hwnd,_):
                    pid=ctypes.c_ulong();ctypes.windll.user32.GetWindowThreadProcessId(hwnd,ctypes.byref(pid))
                    if pid.value==process.pid:ctypes.windll.user32.PostMessageW(hwnd,0x10,0,0)
                    return True
                ctypes.windll.user32.EnumWindows(callback(close_window),0)
                try:process.wait(timeout=5)
                except subprocess.TimeoutExpired:process.terminate();process.wait(timeout=5)
                server.shutdown();server.server_close()
    return results

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('engine',choices=['cef','servo']);parser.add_argument('executable',type=pathlib.Path);parser.add_argument('--runs',type=int,default=3)
    args=parser.parse_args()
    if not args.executable.is_file() or not 1<=args.runs<=10:parser.error('Use an existing binary and 1–10 runs')
    run(args.engine,args.executable.resolve(),args.runs)
