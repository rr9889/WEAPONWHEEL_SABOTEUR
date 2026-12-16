"""Read only the player inventory fields in the local GOG game for wheel diagnostics."""
import ctypes as c,struct,subprocess,time,sys
k=c.windll.kernel32
pid=int(subprocess.check_output(['powershell','-NoProfile','-Command',"(Get-Process Saboteur).Id"]))
proc=k.OpenProcess(0x10,False,pid)
def read(a,n):
    b=c.create_string_buffer(n)
    if not k.ReadProcessMemory(proc,c.c_void_p(a),b,n,None):raise OSError(hex(a))
    return b.raw
def u(a):return int.from_bytes(read(a,4),'little')
last=''
for i in range(int(sys.argv[1]) if len(sys.argv)>1 else 1):
    inv=u(0x1240328)+0x1144
    arr=u(inv+4)
    details=[]
    for slot in range(min(26,u(inv+8)&65535)):
        item=u(arr+8*slot+4)
        if not item: continue
        bp=u(item+0x178)
        if not bp: continue
        details.append(('own=%d '%(u(item+0x1f4)==inv-0x1144))+'%d=%08x cls=%x flags=%x ov=%x'%(slot,u(bp+0x1c),u(item),u(bp+0x74)&255,u(item+0x200)))
    msg=' '.join('%x:%x'%(n,u(inv+n)) for n in [16,20,24,48,52,64,96])+' '+'; '.join(details)
    if last!=msg:print(time.strftime('%H:%M:%S'),msg,flush=True);last=msg
    time.sleep(.1)
k.CloseHandle(proc)

