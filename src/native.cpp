// DirectInput and glyph rasterization adapted from the local DEVMENU_ZSABOTEUR.
#define NOMINMAX
#define DIRECTINPUT_VERSION 0x0800
#include <windows.h>
#include <dinput.h>
#include <d3d9.h>
#include <cmath>
#include <cstdio>
#include <algorithm>
#include "input.h"
extern "C" void wheel_mouse(int active,LONG* delta){
    InterlockedExchange(&g_open,active ? LONG(GetTickCount()) : 0);
    delta[0]=InterlockedExchange(&g_di_dx,0);
    delta[1]=InterlockedExchange(&g_di_dy,0);
    delta[2]=InterlockedExchange(&g_di_dz,0);
}

// ============================================================================================== font atlas
struct Glyph { float u0, v0, u1, v1; int w; };
static Glyph g_glyph[128];
static const int ATLAS = 512, CELL_H = 40;
static BYTE g_atlas_px[ATLAS*ATLAS];
static IDirect3DTexture9* g_font_tex = 0;
static void build_atlas() {
    HDC dc = CreateCompatibleDC(0);
    BITMAPINFO bi = {}; bi.bmiHeader.biSize = sizeof(bi.bmiHeader); bi.bmiHeader.biWidth = ATLAS;
    bi.bmiHeader.biHeight = -ATLAS; bi.bmiHeader.biPlanes = 1; bi.bmiHeader.biBitCount = 32;
    DWORD* bits = 0; HBITMAP bm = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void**)&bits, 0, 0);
    if (!bits) { DeleteDC(dc); return; } HGDIOBJ obm = SelectObject(dc, bm);
    // Slab serif to match the game's stamped weapon-card numerals; Georgia when Rockwell is not installed.
    HFONT font = CreateFontA(-30, 0, 0, 0, FW_BOLD, 0, 0, 0, ANSI_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, "Rockwell");
    HGDIOBJ of = SelectObject(dc, font);
    { char face[64] = ""; GetTextFaceA(dc, 64, face);
      if (_stricmp(face, "Rockwell")) { SelectObject(dc, of); DeleteObject(font);
          font = CreateFontA(-30, 0, 0, 0, FW_BOLD, 0, 0, 0, ANSI_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, "Georgia"); of = SelectObject(dc, font); } }
    SetBkColor(dc, RGB(0, 0, 0)); SetTextColor(dc, RGB(255, 255, 255)); SetBkMode(dc, OPAQUE);
    RECT all = {0, 0, ATLAS, ATLAS}; FillRect(dc, &all, (HBRUSH)GetStockObject(BLACK_BRUSH));
    int x = 2, y = 2;
    for (int c = 32; c < 127; ++c) {
        char s[2] = {(char)c, 0}; SIZE sz; GetTextExtentPoint32A(dc, s, 1, &sz);
        if (x + sz.cx + 4 > ATLAS) { x = 2; y += CELL_H; }
        TextOutA(dc, x, y, s, 1);
        g_glyph[c].u0 = (float)x / ATLAS; g_glyph[c].v0 = (float)y / ATLAS;
        g_glyph[c].u1 = (float)(x + sz.cx) / ATLAS; g_glyph[c].v1 = (float)(y + CELL_H) / ATLAS;
        g_glyph[c].w = sz.cx; x += sz.cx + 4;
    }
    GdiFlush();
    
    for (int i = 0; i < ATLAS * ATLAS; ++i) g_atlas_px[i] = (BYTE)(bits[i] & 0xff);
    SelectObject(dc, of); DeleteObject(font); SelectObject(dc, obm); DeleteObject(bm); DeleteDC(dc);
}

// One atlas for all solids and type. The game's DDS icons contribute their alpha.
using Tex = IDirect3DTexture9*;
using Device = IDirect3DDevice9*;
extern "C" void wheel_release_font(){
    if(g_font_tex){ g_font_tex->Release(); g_font_tex=nullptr; }
}
static bool font(Device d){
    static Device owner=nullptr;
    if(owner==d && g_font_tex) return true;
    if(g_font_tex){ g_font_tex->Release(); g_font_tex=nullptr; }
    build_atlas();
    if(!g_glyph['A'].w) return false;
    Tex t=nullptr;
    if(FAILED(d->CreateTexture(512,512,1,0,D3DFMT_A8R8G8B8,D3DPOOL_MANAGED,&t,nullptr)))return false;
    D3DLOCKED_RECT r;
    if(FAILED(t->LockRect(0,&r,nullptr,0))){ t->Release();return false; }
    for(int y=0;y<512;y++){
        auto row=(DWORD*)((BYTE*)r.pBits+y*r.Pitch);
        for(int x=0;x<512;x++){
            DWORD a=y>504 ? 255 : g_atlas_px[512*y+x];
            row[x]=(a<<24)|0xffffff;
        }
    }
    t->UnlockRect(0); owner=d; g_font_tex=t;return true;
}

struct Entry { Tex icon; float aspect,uv[4]; int equipped; char name[48],type[24],ammo[24]; };
struct V {float x,y,z,rhw; DWORD color; float u,v;};
constexpr float tau=6.283185307f;
// Palette taken from the native HUD: aged-parchment weapon card, warm black, the minimap's deep red ring.
constexpr DWORD parchment=0xffe0d3b0, ink=0xff1b1511, red=0xffb3141c, red_dark=0xff6e0f14, muted=0xffa9997a;
constexpr DWORD milk=parchment, gold=0xffc9a45c;
struct Draw {
    Device d;
    float cx,cy,k;
    V verts[3072];
    int n=0;
    bool ok=true;
    void flush(Tex t=g_font_tex){
        if(!n)return;
        if(FAILED(d->SetTexture(0,t)) || FAILED(d->DrawPrimitiveUP(D3DPT_TRIANGLELIST,n/3,verts,sizeof(V))))ok=false;
        n=0;
    }
    V at(float x,float y,DWORD c,float u=.5f,float v=.994f){
        return {cx+x*k-.5f,cy+y*k-.5f,0,1,c,u,v};
    }
    V polar(float a,float r,DWORD c){
        return at(sinf(a)*r,-cosf(a)*r,c);
    }
    void quad(V a,V b,V c,V e){
        if(n+6>3072) flush();
        verts[n++]=a;verts[n++]=b;verts[n++]=c;
        verts[n++]=c;verts[n++]=b;verts[n++]=e;
    }
    void box(float x,float y,float w,float h,DWORD col){
        quad(at(x,y,col),at(x+w,y,col),at(x,y+h,col),at(x+w,y+h,col));
    }
    void arc(float a,float b,float r,float R,DWORD col,DWORD end=0){
        int steps=std::max(2,int(ceilf((b-a)*34)));
        if(!end)end=col;
        for(int j=0;j<steps;j++){
            float p=a+(b-a)*j/steps,q=a+(b-a)*(j+1)/steps;
            quad(polar(p,r,col),polar(p,R,end),polar(q,r,col),polar(q,R,end));
        }
    }
    void text(const char* s,float x,float y,float sz,float limit,DWORD col,float spacing=1){
        float w=0;
        for(auto p=s;*p;p++) w+=g_glyph[*p&127].w+spacing;
        if(w<=0)return;
        float scale=std::min(sz/30,limit/w);
        x-=scale*(w-spacing)*.5f;
        y-=scale*18;
        for(;*s;s++){
            auto g=g_glyph[*s&127]; float u=x+scale*g.w,v=y+scale*CELL_H;
            quad(at(x,y,col,g.u0,g.v0),at(u,y,col,g.u1,g.v0),
                 at(x,v,col,g.u0,g.v1),at(u,v,col,g.u1,g.v1));
            x+=scale*(g.w+spacing);
        }
    }
    void symbol(const Entry& e,float x,float y,float w,float h,DWORD c){
        if(e.icon){
            flush();
            w=std::min(w,h*e.aspect); h=w/e.aspect; x-=w*.5f;y-=h*.5f;
            const float* b=e.uv;
            quad(at(x,y,c,b[0],b[1]),at(x+w,y,c,b[2],b[1]),at(x,y+h,c,b[0],b[3]),at(x+w,y+h,c,b[2],b[3]));
            flush(e.icon);
        }else{
            float s=std::min(w/70,h/54);
            auto bar=[&](float a,float b,float width,float height){box(x+a*s,y+b*s,width*s,height*s,c);};
            auto shape=[&](float a,float b,float d,float f,float g,float h1,float i,float j){
                quad(at(x+a*s,y+b*s,c),at(x+d*s,y+f*s,c),at(x+g*s,y+h1*s,c),at(x+i*s,y+j*s,c));
            };
            if(!strcmp(e.name,"FISTS")){
                for(int i=0;i<4;i++){
                    float u=-21+i*11.f,v=-22+abs(i-1)*2.f;
                    shape(u+2,v,u+8,v,u,v+3,u+10,v+3);
                    bar(u,v+3,10,14);
                }
                shape(-22,0,22,2,-16,16,15,16);
                shape(-28,-2,-22,-8,-17,16,-12,6);
                shape(-22,-7,-6,-7,-20,-1,-9,-1);
                bar(-15,17,29,6);
            }else if(!strcmp(e.type,"MELEE")){
                // Tilted dagger glyph with a split highlight, guard and pommel.
                shape(-9,2,27,-25,-5,6,16,-11);
                shape(-4,7,17,-10,0,11,11,-3);
                shape(-14,-2,4,16,-17,1,1,19);
                shape(-13,6,-6,13,-26,17,-19,24);
                shape(-27,16,-18,25,-30,19,-21,28);
            }else if(!strcmp(e.type,"DETONATOR")){
                bar(-16,-3,32,25);bar(-2,-19,4,17);bar(-13,-21,26,5);bar(-18,23,36,3);
            }else if(!strcmp(e.name,"RDX CHARGE")){
                bar(-27,-12,54,28);bar(-21,-17,9,4);bar(-5,-19,10,6);
                text("RDX",x,y+2*s,16*s,46*s,c==ink?parchment:ink);
            }else if(!strcmp(e.type,"EXPLOSIVE")){
                for(int i=0;i<3;i++)bar(-23,-16+i*12.f,46,10);
                bar(-15,-19,5,40);bar(10,-19,5,40);bar(22,-1,9,4);bar(28,-10,3,10);
            }else if(!strcmp(e.type,"THROWABLE")){
                bar(-9,-24,18,21);bar(-4,-2,8,25);bar(-6,22,12,3);
            }else if(!strcmp(e.type,"PISTOL")){
                bar(-25,-15,52,9);bar(-23,-5,28,5);
                shape(-23,-1,-11,-1,-29,20,-16,20);
            }else{
                shape(-35,-2,-16,-4,-35,9,-16,2);
                bar(-17,-6,36,8);bar(18,-5,17,4);bar(-6,1,7,10);
            }
        }
    }
};

static void prepare_wheel(Device d){
    d->SetFVF(D3DFVF_XYZRHW|D3DFVF_DIFFUSE|D3DFVF_TEX1);
    d->SetTextureStageState(0,D3DTSS_TEXCOORDINDEX,0);
    d->SetTextureStageState(0,D3DTSS_TEXTURETRANSFORMFLAGS,D3DTTFF_DISABLE);
    d->SetTextureStageState(0,D3DTSS_ALPHAOP,D3DTOP_MODULATE);
    d->SetTextureStageState(0,D3DTSS_ALPHAARG1,D3DTA_TEXTURE);
    d->SetTextureStageState(0,D3DTSS_ALPHAARG2,D3DTA_DIFFUSE);
    for(auto s:{D3DSAMP_ADDRESSU,D3DSAMP_ADDRESSV})d->SetSamplerState(0,s,D3DTADDRESS_CLAMP);
    for(auto s:{D3DSAMP_MAGFILTER,D3DSAMP_MINFILTER})d->SetSamplerState(0,s,D3DTEXF_LINEAR);
    d->SetSamplerState(0,D3DSAMP_MIPFILTER,D3DTEXF_NONE);
}

// A shallow vignette, sight and short directional spatter. No extra render targets
// or default-pool textures survive a device reset.
extern "C" void paint_focus(Device d,int w,int h,int aimed,int age){
    if(!font(d))return;
    prepare_wheel(d);
    Draw p;
    p.d=d; p.k=h/1080.f; p.cx=w*.5f; p.cy=h*.5f;
    if(aimed){
        const float x=w*.5f/p.k;
        for(float side:{-1.f,1.f}){
            p.quad(p.at(side*x,-540,0x640c0806),p.at(side*x*.52f,-540,0x000c0806),
                   p.at(side*x,540,0x640c0806),p.at(side*x*.52f,540,0x000c0806));
        }
        p.arc(0,6.284f,0,4,0xb0000000);
        p.arc(0,6.284f,0,2.5f,0xfff8e7bf);
        for(float a:{1.571f,4.712f}){
            p.arc(a-.54f,a+.54f,12,16,0x9c080503);
            p.arc(a-.47f,a+.47f,13,15,0xdefae8b6);
        }
    }
    if(age<420){
        float t=age/420.f, fade=1-t*t;
        for(int i=0;i<33;++i){
            float a=i*2.39996f, len=(45+(i*71)%163)*(.24f+1.3f*t-t*t*.42f);
            float x=sinf(a)*len,y= -cosf(a)*len*.62f + 98*t*t;
            float r=(1+(i*7)%9)*fade;
            DWORD c=(DWORD(224*fade)<<24)|(i%3?0x79080a:0xb61911);
            float dx=sinf(a)*r,dy=-cosf(a)*r;
            p.quad(p.at(x-dy,y+dx,c),p.at(x+dy,y-dx,c),p.at(x+dx*2.6f,y+dy*2.6f,c),p.at(x+dx*2.8f,y+dy*2.8f,c));
        }

    }
    p.flush();
}

extern "C" int paint_wheel(Device d,int w,int h,const Entry* items,int count,int sel,float age,int page,int pages){
    if(!font(d) || count<1 || sel>=count) return 0;
    prepare_wheel(d);
    Draw p;
    // Reference at 1920 x 1080: hub (1205, 490), inner radius 210,
    // outer radius 337. Constrain the right edge on narrow screens.
    float t=1-std::min(1.f,age/125.f);
    p.d=d; p.k=std::min(w/900.f,h/1080.f)*(1-.055f*t*t);
    p.cx=std::min(w*.627f,w-p.k*404); p.cy=h*.454f;
    float left=-p.cx/p.k, right=(w-p.cx)/p.k,top=-p.cy/p.k,bottom=(h-p.cy)/p.k;
    p.quad(p.at(left,top,0x26060403),p.at(right,top,0xb4110c0a),
           p.at(left,bottom,0x26060403),p.at(right,bottom,0xb4110c0a));
    p.arc(0,tau,0,207,0xd60c0a08,0xec110e0c);
    p.arc(0,tau,205,211,red_dark);
    p.arc(0,tau,211,337,0xd0171310,0xc01a1512);
    p.arc(0,tau,337,340,0xc86e0f14);
    float step=tau/count;
    float width=std::min(128.f,1390.f/count);
    constexpr DWORD paper=parchment;
    for(int i=0;i<count;i++){
        float a=step*i,start=a-step*.5f+.003f,end=a+step*.5f-.003f;
        bool active=i==sel;
        const Entry& e=items[i];
        bool gun=strchr(e.ammo,'/')!=nullptr;
        if(active || gun || e.equipped)
            p.arc(start,end,211,active?350.f:337.f,active?paper:0xb43a2e25);
        if(active){
            p.arc(start,end,207,209,paper);
            for(float b:{start+.025f,end-.025f})p.arc(b-.005f,b+.005f,339,342,ink);
        }
        if(e.equipped)p.arc(a-.07f,a+.07f,211,219,red);
        float R=active?280.f:271.f;
        float x=sinf(a)*R,y=-cosf(a)*R;
        DWORD tint=active?ink:paper;
        p.symbol(e,x,y-(gun?0:11),width,gun?66.f:58.f,tint);
        if(gun){
            float radius=(count>22 && (i%2))?392.f:360.f;
            float u=sinf(a)*radius,v=-cosf(a)*radius;

            if(count<15 && fabsf(cosf(a))<.28f)v+=22;
            p.box(u-40,v-15,80,30,0xff120d0a);
            p.box(u-24,v-12,61,24,paper);
            p.box(u-34,v-7,4,14,paper);
            p.text(e.ammo,u+6,v,18,55,ink,.5f);
        }else if(*e.ammo){
            p.text(e.ammo,x,y+33,20,50,tint);
        }else if(!e.icon){
            p.text(e.name,x,y+34,16,width,tint);
        }
    }
    if(sel>=0){
        auto& e=items[sel];
        p.text(e.name,0,-91,29,320,paper,3);
        p.box(-63,-57,126,105,paper);
        p.symbol(e,0,-4,105,74,ink);
        p.text(e.type,0,77,19,290,muted,3);
        p.text(e.equipped?"EQUIPPED":"RELEASE TO EQUIP",0,110,16,275,e.equipped?0xffd23a3f:muted,2);
        if(*e.ammo){
            char detail[96];
            sprintf_s(detail,strchr(e.ammo,'/')?"Loaded / Reserve     %s":"Carried     %s",e.ammo);
            p.text(detail,0,407,22,474,paper);
        }
    }else{
        p.text("+",0,-11,34,60,paper);
        p.text("SELECT ITEM",0,34,20,270,paper,2);
    }
    if(pages>1){
        char hint[96];sprintf_s(hint,"<   %d / %d   >      SCROLL OR PGUP / PGDN",page,pages);
        p.box(-202,-461,404,42,0xdc120d0b); p.box(-202,-421,404,2,red_dark);
        p.text(hint,0,-440,18,370,paper,1);
    }
    p.text("MOUSE / ARROWS    SELECT          ESC    CANCEL",0,445,17,521,muted,1);
    p.flush();
    return p.ok;
}


