"""Build the player-facing Steam release: dist/WeaponWheel-<version>-Steam.zip

usage: python -I tools/package.py [--tools DIR]

The zip works three ways: Install.bat (standalone installer with backup + uninstall), the Saboteur Mod Manager (it reads the
saboteur-mod.toml at the top and installs the files under game/), or copying game/ into the game folder by hand.
Contents:
  game/scripts/MoreSlots.asi            release/MoreSlots.asi (must equal the current cargo build)
  game/scripts/MoreSlots.ini            packaging/MoreSlots.ini
  game/SABSE/mods/weaponwheel/*.lua     dagger/*.lua
  game/dinput8.dll                      Ultimate ASI Loader 9.7.4 x86 (MIT), installed only when the game has no loader
  installer/WeaponWheel.ps1, files.txt  the installer and the list of files with their SHA-256
  installer/tools/sab_pack.exe, sab_dtex.exe + licence   (saboteur-modding-tools, MIT) to copy HUD icons from the player's packs
  Install.bat, Uninstall.bat, Install-Icons.bat, README.txt, saboteur-mod.toml, SHA256SUMS.txt
No game file is included.
"""
import argparse, hashlib, re, shutil, sys, tomllib, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PKG = ROOT / "packaging"
TOOLS = Path(r"C:\Users\Admin\Documents\Saboteur Modding\saboteur-tools-0.4.0\bin\saboteur-modding-tools-0.4.0-win64")
# Ultimate ASI Loader 9.7.4 (Win32), the same file SKIPINTRO_SABOTEUR 1.2.2 ships
LOADER = Path(r"C:\Users\Admin\Documents\SaboteurModdingSTEAM\SKIPINTRO_SABOTEUR_STEAM\SKIPINTRO_SABOTEUR-1.2.2")
LOADER_SHA = "d5a059aa467a7a7127c8f6169f79fa63ff0f55986ee9eb2fd9a281bebf2aa2e6"


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--tools", default=str(TOOLS))
    ap.add_argument("--loader", default=str(LOADER), help="folder with dinput8.dll + LICENSE-UltimateASILoader.txt")
    a = ap.parse_args(argv)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    asi = ROOT / "release" / "MoreSlots.asi"
    built = ROOT / "target" / "i686-pc-windows-msvc" / "release" / "moreslots.dll"
    if built.exists() and sha(built) != sha(asi):
        raise SystemExit("release/MoreSlots.asi is not the current build: run install.ps1 build first")
    tools = Path(a.tools)
    for t in ("sab_pack.exe", "sab_dtex.exe", "LICENSE"):
        if not (tools / t).is_file():
            raise SystemExit(f"missing {tools / t} (saboteur-modding-tools 0.4.0; pass --tools)")

    loader = Path(a.loader)
    if sha(loader / "dinput8.dll") != LOADER_SHA or not (loader / "LICENSE-UltimateASILoader.txt").is_file():
        raise SystemExit(f"{loader}: dinput8.dll is not Ultimate ASI Loader 9.7.4 or its licence is missing")
    name = f"WeaponWheel-{version}-Steam"
    out = ROOT / "dist" / name
    if out.exists():
        shutil.rmtree(out)
    game = out / "game"
    files = [("scripts/MoreSlots.asi", asi), ("scripts/MoreSlots.ini", PKG / "MoreSlots.ini")] + \
            [(f"SABSE/mods/weaponwheel/{p.name}", p) for p in sorted((ROOT / "dagger").glob("*.lua"))] + \
            [("dinput8.dll", loader / "dinput8.dll")]
    for rel, src in files:
        (game / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, game / rel)
    inst = out / "installer"
    (inst / "tools").mkdir(parents=True)
    shutil.copyfile(PKG / "installer" / "WeaponWheel.ps1", inst / "WeaponWheel.ps1")
    for t in ("sab_pack.exe", "sab_dtex.exe"):
        shutil.copyfile(tools / t, inst / "tools" / t)
    shutil.copyfile(tools / "LICENSE", inst / "tools" / "LICENSE-saboteur-modding-tools.txt")
    shutil.copyfile(loader / "LICENSE-UltimateASILoader.txt", out / "LICENSE-UltimateASILoader.txt")
    (inst / "files.txt").write_text("# path<TAB>sha256 (installed exactly as listed; checked after copying)\r\n" +
                                    "".join(f"{rel.replace('/', chr(92))}\t{sha(game / rel)}\r\n" for rel, _s in files), encoding="ascii")
    for f in ("Install.bat", "Uninstall.bat", "Install-Icons.bat"):
        shutil.copyfile(PKG / f, out / f)
    (out / "README.txt").write_text((PKG / "README.txt").read_text(encoding="utf-8").replace("{version}", version).replace("\r\n", "\n")
                                    .replace("\n", "\r\n"), encoding="utf-8", newline="")

    # the manifest the Saboteur Mod Manager reads (same id as its moreslots manifest, so installing it is an update, not a conflict)
    m = ["# Saboteur Mod Manager manifest for this package (schema: DECOMP_ZSABOTEUR/manifests/schema.md). Files are under game/.",
         "[mod]", 'id = "moreslots"', f"name = {q('Weapon Wheel ' + version + ' (Steam)')}", 'kind = "asi"',
         'source = "https://github.com/rr9889/WEAPONWHEEL_SABOTEUR (src/lib.rs)"', 'source_matches_binary = "yes"',
         f"note = {q('release package ' + name + '; MoreSlots.asi ' + sha(asi)[:16] + ' built from the repository source')}", ""]
    for rel, _s in files:
        m += ["[[file]]", f"path = {q(rel)}", f"sha256 = {q(sha(game / rel)[:16])}"]
        if rel.endswith(".ini"):
            m.append("user_config = true")
        m += [f"evidence = {q('release package game/' + rel)}", ""]
    base = (PKG / "manifest-base.toml").read_text(encoding="utf-8")
    m.append(base[base.index("[exe]"):].rstrip())
    m += ["", "[meta]", 'name = "Weapon Wheel"', f"version = {q(version)}", 'author = "rr9889"',
          'summary = "Hold Q for a radial weapon wheel: up to 16 guns plus explosives and throwables, paged, with the game\'s own icons; '
          'with SABSE, a dagger with swings and takedowns."',
          'notes = "Replaces MoreSlots (it is built from it) and uses the same settings file. The dagger needs SABSE. '
          'Patches game code in memory only after checking it; the exe on disk is not changed."',
          'website = "https://github.com/rr9889/WEAPONWHEEL_SABOTEUR"', "",
          "[release]", 'github = "rr9889/WEAPONWHEEL_SABOTEUR"', f"version = {q(version)}",
          'evidence = "GitHub releases of the repository"', ""]
    text = "\n".join(m)
    tomllib.loads(text)
    (out / "saboteur-mod.toml").write_text(text, encoding="utf-8", newline="\n")

    sums = sorted(p for p in out.rglob("*") if p.is_file())
    (out / "SHA256SUMS.txt").write_text("".join(f"{sha(p)}  {p.relative_to(out).as_posix()}\n" for p in sums), encoding="ascii")
    z = ROOT / "dist" / f"{name}.zip"
    with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for p in sorted(out.rglob("*")):
            if p.is_file():
                zf.write(p, f"{name}/{p.relative_to(out).as_posix()}")
    print(f"{z}  {z.stat().st_size / 1024:.0f} KB  sha256 {sha(z)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
