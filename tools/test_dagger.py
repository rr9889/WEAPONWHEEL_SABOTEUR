from pathlib import Path
from lupa.lua51 import LuaRuntime
lua = LuaRuntime()
lua.execute("""
SABSE={every=function(t,f) tick=f end,log=function(s) assert(not s:find("error"),s) end}
Util={GetHandleByName=function() return 1 end}
hp,dir,dist,swings,enemy=100,0,1,0,true
package.loadlib=function(path,name)
 assert(name=="wheel_nearby")
 return function() if crowd then return 2,4,5,6,7,8 elseif directory then return 2 end end
end
scares,noises,sprints=0,0,{}
Combat={BroadcastSound=function(h,r,level) assert(h==1 and r==12) noises=noises+1 end,
 IsCombatant=function(h) return h==2 or h==5 end}
Nav={MoveToPoint=function(h,x,y,z,m) assert(m==3 and h==4 and z>4) sprints[#sprints+1]=h end}
Util.GetNameFromHandle=function(h) if h==6 then return 'mission_actor' end end
sounds={}
Sound={AttachSoundEvent=function(h,name) sounds[name]=(sounds[name] or 0)+1 end}
Object={IsHuman=function(h) return h==1 or h==2 or h>=4 end,GetHealth=function(h) return h~=2 and 100 or hp end,
 SetHealth=function(h,v) assert(h==2) hp=v end, Kill=function(h) assert(h==2) hp=0 end,
 IsDead=function() return false end, GetPosition=function(h) return 0,0,h==8 and 20 or h==7 and 10 or (h-1)*dist end}
Actor={BroadcastScaryEvent=function(h) assert(h==1) scares=scares+1 end,SetFacingDir=function(h,angle) facing=angle end, GetVehicle=function() return 0 end, GetFacingDir=function(h) return h==1 and 0 or dir end,
 CalcFacingTo=function(h) return h==1 and 0 or 180 end,
 PlayAnimation=function(h) if h==1 then swings=swings+1 end end}
Sensory={GetAllCanSee=function() return all and {3,2} or {} end,CanSee=function(h) return h~=7 end,
 GetVisibleEnemyList=function() return enemy and {2} or {} end}
io.open=function(path,mode)
 if path:find("aim") then return {read=function() return aim end,close=function() end} end
 if mode=="rb" and not id then return end
 return {read=function() return id end, write=function(_,line) ack=line end, close=function() end}
end
""")
lua.execute(Path("dagger/main.lua").read_text(encoding="utf-8-sig"))
lua.execute("""
dir=180 id='1-E-S' tick() assert(hp==100 and swings==0)
dir=0 dist=4 id='2-E-S' tick() assert(hp==100)
dist=1 id='3-A-S' tick() tick() assert(hp==100 and swings==1)
id='3-A-H' tick() tick() assert(hp==50 and swings==1 and scares==1 and noises==1)
enemy=false id='4-B-S' tick() id='4-B-H' tick() assert(hp==50 and swings==2)
enemy=true id='5-E-S' tick() dir=180 id='5-E-H' tick() assert(hp==50)
dir=0 id='6-E-S' tick() id='6-E-H' tick() assert(hp==0 and swings==4)
assert(scares==1 and noises==1) hp=100 id='7-A-H' tick() assert(hp==100)
id='8-B-S' tick() dist=9 id='8-B-H' tick() assert(hp==100 and swings==5)
id='arbitrary' tick() assert(hp==100 and swings==5)
assert(sounds.Sean_MEL_Punch==3 and sounds.punch_whoosh==5 and sounds.punch_body==2)
enemy=false all=true dist=1 id='10-B-S' tick() assert(hp==100)
id='10-B-H' tick() assert(hp==50 and ack=='10-B-D' and sounds.punch_body==3)
all=false directory=true crowd=true id='12-A-S' tick() id='12-A-H' tick()
assert(hp==0 and ack=='12-A-D' and sounds.punch_body==4)
assert(#sprints==1 and scares==3 and noises==3)\nObject.SetHealth=function() end
hp=120 id='11-A-S' tick() id='11-A-H' tick() assert(hp==120 and ack=='12-A-D' and sounds.punch_body==4)
assert(scares==3 and #sprints==1) id=nil aim='103 -3 0' tick() assert(facing==90)
""")
print("Lua 5.1 dagger simulation passed")
