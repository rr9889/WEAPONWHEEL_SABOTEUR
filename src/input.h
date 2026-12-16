// ============================================================================================== DirectInput hooks
static volatile LONG g_open = 0; static bool capturing(){return g_open && DWORD(GetTickCount()-DWORD(g_open)) < 300;}                         // menu visible: block game input
static volatile LONG g_di_dx = 0, g_di_dy = 0, g_di_dz = 0;
typedef HRESULT(__stdcall* GCAPS)(void*, LPDIDEVCAPS);
static int dev_type(void* dev) {   // 0x12 mouse, 0x13 keyboard (DI8DEVTYPE_*)

    DIDEVCAPS c = {}; c.dwSize = sizeof(c);
    GCAPS caps = (*(GCAPS**)dev)[3];
    int t = SUCCEEDED(caps(dev, &c)) ? (int)(c.dwDevType & 0xff) : 0;

    return t;
}
static void mouse_state(const BYTE* s, DWORD cb) {
    if (cb < 16) return;
    const LONG* l = (const LONG*)s; InterlockedExchangeAdd(&g_di_dx, l[0]); InterlockedExchangeAdd(&g_di_dy, l[1]); InterlockedExchangeAdd(&g_di_dz, l[2]);
}
static void mouse_events(const DIDEVICEOBJECTDATA* d, DWORD n, DWORD cb) {
    for (DWORD i = 0; i < n; ++i) {
        const DIDEVICEOBJECTDATA* e = (const DIDEVICEOBJECTDATA*)((const BYTE*)d + i * cb);
        if (e->dwOfs == DIMOFS_X) InterlockedExchangeAdd(&g_di_dx, (LONG)e->dwData);
        else if (e->dwOfs == DIMOFS_Y) InterlockedExchangeAdd(&g_di_dy, (LONG)e->dwData);
        else if (e->dwOfs == DIMOFS_Z) InterlockedExchangeAdd(&g_di_dz, (LONG)e->dwData);
    }
}

// The stock bindings overlap attack, bash and interact. Own only these
// presses while the player update confirms the dagger in Sean's hand.
static volatile LONG g_dagger=0, g_down=0, g_edges=0;
static bool dagger_active(){
    return g_dagger && DWORD(GetTickCount()-DWORD(g_dagger))<180;
}
static void dagger_button(LONG bit, bool down){
    if(!down) InterlockedAnd(&g_down,~bit);
    else if(!(InterlockedOr(&g_down,bit)&bit)) InterlockedOr(&g_edges,bit);
}
extern "C" LONG dagger_input(int active){
    if(!active || !dagger_active()){
        InterlockedExchange(&g_down,0);
        InterlockedExchange(&g_edges,0);
    }
    InterlockedExchange(&g_dagger,active?LONG(GetTickCount()):0);
    return InterlockedExchange(&g_edges,0);
}
static DWORD dagger_events(BYTE* data,DWORD cb,DWORD count,bool mouse,bool peek){
    if(!data || cb<8 || !dagger_active())return count;
    DWORD kept=0;
    for(DWORD i=0;i<count;++i){
        BYTE* e=data+i*cb;
        DWORD offset,value;
        memcpy(&offset,e,4); memcpy(&value,e+4,4);
        LONG bit=mouse?(offset==DIMOFS_BUTTON0?4:offset==DIMOFS_BUTTON1?8:0):(offset==DIK_E?1:offset==DIK_F?2:0);
        if(bit){
            if(!peek && bit!=8) dagger_button(bit,(value&0x80)!=0);
            continue;
        }
        if(kept!=i)memmove(data+kept*cb,e,cb);
        ++kept;
    }
    return kept;
}

// Number row only. Keep the rest of the keyboard intact during ordinary gameplay.
// Stop filtering automatically if the game stops updating the player inventory.
static volatile LONG g_only=0;
static bool only(){return g_only && DWORD(GetTickCount()-DWORD(g_only))<300;}
static volatile LONG g_q=0,g_tap=0;
static bool remap(){return g_q && DWORD(GetTickCount()-DWORD(g_q))<300;}
extern "C" void wheel_tap(){InterlockedExchange(&g_tap,LONG(GetTickCount()));}
extern "C" void wheel_mode(int enabled,int q){
    InterlockedExchange(&g_q,q?LONG(GetTickCount()):0);
    InterlockedExchange(&g_only,enabled?LONG(GetTickCount()):0);
}
extern "C" void filter_keys(BYTE* data,DWORD cb){
    if(cb>DIK_5)memset(data+DIK_1,0,5);
}
extern "C" DWORD filter_events(BYTE* data,DWORD cb,DWORD n){
    if(cb<8)return n;
    DWORD kept=0;
    for(DWORD i=0;i<n;i++){
        BYTE* e=data+i*cb;
        DWORD offset; memcpy(&offset,e,4);
        if(only() && offset>=DIK_1 && offset<=DIK_5)continue;
        if(remap()){
            if(offset==DIK_Q)continue;
            if(offset==DIK_G){offset=DIK_Q;memcpy(e,&offset,4);}
        }
        if(kept!=i)memmove(data+kept*cb,e,cb);
        ++kept;
    }
    return kept;
}
extern "C" void on_state(void* dev,DWORD cb,BYTE* data){
    bool open=capturing();
    if(!open && !only() && !remap() && !dagger_active())return;
    int type=dev_type(dev);
    if(!open && dagger_active()){
        if(type==DI8DEVTYPE_MOUSE && cb>DIMOFS_BUTTON0){
            dagger_button(4,(data[DIMOFS_BUTTON0]&0x80)!=0);
            data[DIMOFS_BUTTON0]=0;
            if(cb>DIMOFS_BUTTON1)data[DIMOFS_BUTTON1]=0;
        }
        if(type==DI8DEVTYPE_KEYBOARD && cb>DIK_F){
            dagger_button(1,(data[DIK_E]&0x80)!=0);
            dagger_button(2,(data[DIK_F]&0x80)!=0);
            data[DIK_E]=data[DIK_F]=0;
        }
    }
    if(open && type==DI8DEVTYPE_MOUSE){mouse_state(data,cb);memset(data,0,cb);}
    if(type==DI8DEVTYPE_KEYBOARD){
        if(open)memset(data,0,cb);
        else {
            if(only())filter_keys(data,cb);
            if(remap() && cb>DIK_G){
                bool tap=g_tap && DWORD(GetTickCount()-DWORD(g_tap))<70;
                data[DIK_Q]=tap?0x80:data[DIK_G];
                data[DIK_G]=0;
            }
        }
    }
}
extern "C" void on_events(void* dev,DWORD cb,LPDIDEVICEOBJECTDATA d,LPDWORD n,DWORD flags){
    bool open=capturing();
    if(!open && !only() && !remap() && !dagger_active())return;
    int type=dev_type(dev);
    if(!open && (type==DI8DEVTYPE_KEYBOARD || type==DI8DEVTYPE_MOUSE))
        *n=dagger_events((BYTE*)d,cb,*n,type==DI8DEVTYPE_MOUSE,(flags&DIGDD_PEEK)!=0);
    if(open && type==DI8DEVTYPE_MOUSE){
        if(d && cb>=8 && !(flags&DIGDD_PEEK))mouse_events(d,*n,cb);
        *n=0;
    }
    if(type==DI8DEVTYPE_KEYBOARD){
        if(open)*n=0;
        else if(d)*n=filter_events((BYTE*)d,cb,*n);
    }
}

// Called on suspension, including when the game's own updates have stopped.
extern "C" void wheel_release(){
    dagger_input(0);
    for (auto p : {&g_open,&g_only,&g_q,&g_tap,&g_di_dx,&g_di_dy,&g_di_dz})
        InterlockedExchange(p,0);
}

// Query DI8's shared ANSI/Unicode tables. Keep the module loaded exactly once.
// The game owns its actual devices and their acquisition policy.
extern "C" UINT_PTR input_table(int pass){
    using DI8C = HRESULT (WINAPI *)(HINSTANCE,DWORD,REFIID,LPVOID*,LPUNKNOWN);
    static HMODULE module=LoadLibraryA("dinput8.dll");
    if(!module)return 0;
    auto create=(DI8C)GetProcAddress(module,"DirectInput8Create");
    if(!create)return 0;
    void* di=nullptr;
    if(FAILED(create(GetModuleHandleA(0),DIRECTINPUT_VERSION,
        pass?IID_IDirectInput8W:IID_IDirectInput8A,&di,0)) || !di)return 0;
    using CD=HRESULT (__stdcall *)(void*,REFGUID,void**,void*);
    auto make=(CD)(*(void***)di)[3];
    void* dev=nullptr;
    UINT_PTR table=0;
    if(SUCCEEDED(make(di,GUID_SysMouse,&dev,0)) && dev){
        table=*(UINT_PTR*)dev;
        ((IUnknown*)dev)->Release();
    }
    ((IUnknown*)di)->Release();
    return table;
}
