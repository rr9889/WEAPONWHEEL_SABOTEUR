-- Only the fixed local item can be requested. Never load code or names from the file.
local api = SABSE
local path = "SABSE/wheel_dagger.req"
local G = getmetatable(_G) and getmetatable(_G).__index or _G
local generation = {}
rawset(G, "WHEEL_OWNER", generation)
api.every(0.15, function()
    if rawget(G,"WHEEL_OWNER") ~= generation then return end
    local f = io.open(path, "rb")
    if not f then return end
    local id = f:read("*l")
    f:close()
    if not id or not id:match("^%d+%-%d+$") or rawget(G,"WHEEL_LAST")==id then return end
    local h = Util.GetHandleByName("Saboteur")
    if not h or h == 0 then return end
    rawset(G,"WHEEL_LAST",id)
    local ok, result = pcall(Inventory.GiveItem,h,"WP_MEL_Dagger_DLC",false)
    api.log("wheel dagger "..id.." give="..tostring(ok).." result="..tostring(result))
end)
api.log("wheel dagger ready")

-- Only a short fixed command from the inventory update is accepted.
-- S requests an animation. H is sent only after its exact SEQC is active
-- with the same dagger in slot zero at the intended contact frame.
local clips = {A="mel_R_RH_jab_W", B="Mel_haymaker_Right", E="stealthkill_stab_low"}
local actionPath="SABSE/wheel_attack.req"
local last, pending, aimId
local actors
if package and type(package.loadlib)=="function" then
    local ok,fn=pcall(package.loadlib,".\\scripts\\MoreSlots.asi","wheel_nearby")
    if ok and type(fn)=="function" then actors=fn end
end
api.log("dagger actor directory "..(actors and "ready" or "unavailable"))
local function sound(h,name)
    local ok,err=pcall(Sound.AttachSoundEvent,h,name)
    if not ok then api.log("dagger sound error "..tostring(err)) end
end
local function onFoot(h)
    if not h or h==0 or not Object.IsHuman(h) then return false end
    local v=Actor.GetVehicle(h)
    return (not v or v==0) and (Object.GetHealth(h) or 0)>0
end
local function alignment(a,b,dir)
    local bearing=Actor.CalcFacingTo(a,b)
    if not bearing or not dir then return -1 end
    return math.cos(math.rad(dir-bearing))
end
local function nearby(h,p,behind,dir)
    if p==h or not onFoot(p) then return end
    local x,y,z=Object.GetPosition(h)
    local a,b,c=Object.GetPosition(p)
    if not x or not a or math.abs(b-y)>1.15 then return end
    local d=(a-x)^2+(b-y)^2+(c-z)^2
    if d>2.05^2 or alignment(h,p,dir)<0.30 then return end
    if behind then
        local facing=Actor.GetFacingDir(p)
        if not facing or alignment(p,h,facing)>=-0.5 then return end
    end
    return d
end
local function target(h,behind,dir)
    local seen,best,limit,count={},nil,math.huge,0
    local function scan(t)
        if type(t)~="table" then return end
        for _,p in pairs(t) do
            if p and not seen[p] and p~=h then
                seen[p]=true
                count=count+1
                local d=nearby(h,p,behind,dir)
                if d and d<limit then best,limit=p,d end
            end
        end
    end
    scan(Sensory.GetVisibleEnemyList(h))
    -- The hostility list can stay empty even when a guard is in front of Sean.
    if not best then scan(Sensory.GetAllCanSee(h)) end
    if not best and actors then scan({actors()}) end
    return best,count
end
local function focus()
    local f=io.open("SABSE/wheel_aim.req","rb")
    if not f then return end
    local line=f:read("*l")
    f:close()
    if not line then return end
    local id,x,z=line:match("^(%d+) ([%d%.%-]+) ([%d%.%-]+)$")
    x,z=tonumber(x),tonumber(z)
    if not id or id==aimId or not x or not z then return end
    aimId=id
    if pending then return end
    local h=Util.GetHandleByName("Saboteur")
    if not onFoot(h) then return end
    local px,_,pz=Object.GetPosition(h)
    if not px then return end
    local dx,dz=px-x,pz-z
    local d=dx*dx+dz*dz
    if d>0.09 and d<144 then
        Actor.SetFacingDir(h,math.deg(math.atan2(dx,dz)))
    end
end
-- Native panic and noise events allow the AI to choose its reactions. For
-- ordinary pedestrians also give a one-off panic run away from the scene.
-- No global alert level, permanent AI toggle, or faction reassignment.
local function witnesses(h,victim,quiet,alive)
    local x,y,z=Object.GetPosition(h)
    if not x then return end
    local heard,people={},{}
    local function consider(p)
        if p==h or not p or heard[p] then return end
        heard[p]=true
        if not onFoot(p) then return end
        local a,b,c=Object.GetPosition(p)
        if not a or math.abs(b-y)>2.5 then return end
        local dx,dz=a-x,c-z
        local d=math.sqrt(dx*dx+dz*dz)
        if d>14 then return end
        -- Ordinary blows can be heard up close. A rear action needs a witness.
        if p~=victim and (quiet or d>7) and not Sensory.CanSee(p,h) then return end
        people[#people+1]={p=p,x=a,y=b,z=c,dx=dx,dz=dz,d=d}
    end
    if alive then consider(victim) end
    if actors then for _,p in ipairs({actors()}) do consider(p) end end
    if quiet and #people==0 then return end
    local radius=quiet and 6 or 14
    if type(Actor.BroadcastScaryEvent)=="function" then Actor.BroadcastScaryEvent(h,radius) end
    if not quiet then Combat.BroadcastSound(h,12,40,false) end
    local fleeing,combatants=0,0
    for _,w in ipairs(people) do
        local p=w.p
        if Combat.IsCombatant(p) then
            combatants=combatants+1
        else
            local name=Util.GetNameFromHandle(p)
            if (not name or name=="") and w.d>0.05 then
                -- Nav.MoveToPoint mode 3 = cMOVE_PANIC in __MagicNumbers.lua.
                local stride=11/w.d
                Nav.MoveToPoint(p,w.x+w.dx*stride,w.y,w.z+w.dz*stride,3)
                fleeing=fleeing+1
            end
        end
    end
    api.log("dagger reaction nearby="..#people.." flee="..fleeing.." combatants="..combatants)
end
local function perform(id,move,phase)
    local h=Util.GetHandleByName("Saboteur")
    if not onFoot(h) then pending=nil return end
    if phase=="S" then
        pending=nil
        local dir=Actor.GetFacingDir(h)
        local victim,count=target(h,move=="E",dir)
        if move=="E" and not victim then
            api.log("dagger E skipped, candidates="..count)
            return
        end
        Actor.PlayAnimation(h,clips[move],-1,false,nil,nil,nil,nil,false,nil,true)
        pending={id=id,move=move,owner=h,victim=victim,dir=dir}
        if move~="E" then sound(h,"Sean_MEL_Punch") end
        sound(h,"punch_whoosh")
        api.log("dagger requested "..clips[move].." candidates="..count.." inReach="..tostring(victim~=nil))
        return
    end
    local a=pending
    pending=nil
    if not a or a.id~=id or a.move~=move or h~=a.owner then return end
    local p=a.victim
    if not nearby(h,p,move=="E",a.dir) then
        if move=="E" then return end
        p=target(h,false,a.dir)
    end
    if not p then api.log("dagger free swing") return end
    local hp=Object.GetHealth(p)
    local lethal=move=="E" or hp<=50
    if move=="E" then Actor.PlayAnimation(p,"stealthkill_stab_low_v") end
    if lethal then Object.Kill(p) else Object.SetHealth(p,hp-50) end
    local after=Object.GetHealth(p)
    if not after and Object.IsDead(p) then after=0 end
    api.log("dagger contact "..tostring(hp).." -> "..tostring(after))
    if not after or after>=hp then return end
    local f=io.open(actionPath,"wb")
    if f then f:write(id.."-"..move.."-D") f:close() end
    sound(h,"punch_body")
    if not lethal then Actor.PlayAnimation(p,"hit_f_high",-1,false,nil,nil,nil,nil,false,nil,true) end
    local ok,err=pcall(witnesses,h,p,move=="E",not lethal)
    if not ok then api.log("dagger reaction error "..tostring(err)) end
end
api.every(0.025,function()
    if rawget(G,"WHEEL_OWNER") ~= generation then return end
    local f=io.open(actionPath,"rb")
    if not f then
        pending=nil
        local ok,err=pcall(focus)
        if not ok then api.log("dagger focus error "..tostring(err)) end
        return
    end
    local line=f:read("*l")
    f:close()
    if not line or line==last then return end
    local id,move,phase=line:match("^(%d+)%-([ABE])%-([SH])$")
    if not id then return end
    last=line
    local ok,err=pcall(perform,id,move,phase)
    if not ok then api.log("dagger action error "..tostring(err)) end
end)
