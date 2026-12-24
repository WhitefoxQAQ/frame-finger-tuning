"""TLS hand relay. Only serve the PC named by the current Steam Link session."""
import os,sys,ssl,json,socket,time,subprocess as sp,hmac,ipaddress,select,signal,contextlib
from pathlib import Path
BASE=Path(__file__).resolve().parent
HOME=Path.home()
def log_path():
    try:
        paths=json.loads((HOME/'.config/openvr/openvrpaths.vrpath').read_text())
        return Path(paths['log'][0])/'vrlink.txt'
    except (OSError,KeyError,ValueError,IndexError):
        return HOME/'.local/share/Steam/logs/vrlink.txt'
LOG=log_path()
def peers(buf):
    if 'UDPServerAddresses:' not in buf:return set()
    lines=buf.rsplit('UDPServerAddresses:',1)[1].splitlines()
    out=set()
    for line in lines[:18]:
        if not line.strip():continue
        text=line.partition('] - ')[-1].strip().rstrip('*').strip()
        try:addr=ipaddress.ip_address(text)
        except ValueError:break
        if addr.version==4 and addr.is_private and not addr.is_loopback:out.add(str(addr))
    return out
def session():
    try:
        pid=sp.check_output(['pgrep','-u',str(os.getuid()),'-x','vrlinkrunthread'],stderr=sp.DEVNULL).split()[0].decode()
        return pid
    except (OSError,IndexError,sp.CalledProcessError):return None
def addresses(path=None):
    # Search backwards for the last announcement, even in a long session.
    # Never combine peers from different announcements or rotated files.
    marker=b'UDPServerAddresses:'
    try:
        with (path or LOG).open('rb') as f:
            end=os.fstat(f.fileno()).st_size
            suffix=b''
            while end:
                start=max(0,end-65536)
                f.seek(start)
                block=f.read(end-start)
                if len(block)!=end-start:return set()
                data=block+suffix
                if marker in data:return peers(data.decode(errors='replace'))
                suffix=data[:8192]
                end=start
    except OSError:pass
    return set()
def receive(conn,n):
    buf=b''
    while len(buf)<n:
        b=conn.recv(n-len(buf))
        if not b:raise ConnectionError()
        buf+=b
    return buf
def stream(conn,pid):
    conn.settimeout(2)
    hello=receive(conn,52)
    if hello[:4]!=b'FCA1':return
    ident=hello[4:20].hex()
    key=(BASE/'pairs'/ident).read_bytes()
    if len(key)!=32 or not hmac.compare_digest(key,hello[20:]):return
    conn.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
    conn.settimeout(0.65)
    with sp.Popen([sys.executable,'-u',str(BASE/'send-hand.py')],stdout=sp.PIPE,bufsize=0) as p:
        try:
            deadline=0
            while True:
                now=time.monotonic()
                if now>=deadline:
                    if session()!=pid or not (BASE/'pairs'/ident).exists():break
                    deadline=now+.6
                if not select.select([p.stdout],[],[],2)[0]:break
                out=os.read(p.stdout.fileno(),8192)
                if not out:break
                conn.sendall(out)
        finally:
            if p.poll() is None:
                p.send_signal(signal.SIGINT)
                try:p.wait(1.5)
                except sp.TimeoutExpired:p.terminate()
def run():
    ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version=ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(str(BASE/'leaf.pem'),str(BASE/'leaf.key'))
    port=int((BASE/'port').read_text())
    while True:
        pid=session()
        if not pid:
            time.sleep(1)
            continue
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind(('',port))
            listener.listen(3)
            listener.settimeout(.75)
            while session()==pid:
                try:raw,(ip,_)=listener.accept()
                except socket.timeout:continue
                with raw:
                    # A multi-link reconnect can change the PC address without changing the stream PID.
                    if ip not in addresses():continue
                    raw.settimeout(1.5)
                    raw.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
                    with contextlib.suppress(OSError,ValueError):
                        with ctx.wrap_socket(raw,server_side=True) as conn:stream(conn,pid)
if __name__=='__main__':run()
