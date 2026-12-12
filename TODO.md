# TODO

- **Native game against the QVM game** (`harness/lockstep.sh x64-vk game`
  runs both on the same calls and compares every entity, player state and
  trap call after each frame): identical on every map but one.
  - q3ctf1 with five bots (CTF, 90 s of q3sim time): at frame 1829 bot 0's
    `EA_View` angles differ (-19.55 against -12.08 yaw/pitch) with every trap
    call before it identical, so the cause is in the game's own bot code
    (`ideal_viewangles`, probably from movement or CTF goal handling in
    ai_dmq3/ai_dmnet), not yet found. Observed by
    `harness/lockstep.sh x64-vk game q3ctf1`, which prints the first
    differing call or field and reports it as KNOWN DEVIATION.
  - The native game lends all of `g.clients` (64 player states) where a QVM
    locates `maxclients`: the state hash and dump compare the first
    `maxclients`. Nothing outside the engine can see the rest.
- **Frame rate on lavapipe.** The GPU timedemo is back (925 fps, ash 913),
  but on lavapipe (Xvfb) wgpu gives 233 fps against ash's 361. The main
  thread is now bound by the QVM interpreter (`VM_CallInterpreted`, ~35%).
- **Behaviour changes to confirm against 1.32:**
  - cgame's and ui's `MEMORY_REMAINING` return fixed values (64 MB, and
    `c_int::MAX`): there is no hunk.
  - Some out-of-bounds reads that read garbage in the C now stop at the
    bound or raise ERR_DROP.
  - A NULL configstring is the empty string.
  - `SV_Shutdown` with no message prints "(null)".
  - The renderer's cinematic path no longer calls `Con_Close`.
- **Input not covered by `harness/input.sh`:** real fullscreen (Xvfb has no
  window manager), gamepads (gilrs), mouse clicks in menus, pointer grab and
  focus loss, dead and non-Latin keys, Ctrl shortcuts such as paste, IME
  composition.
- **`.claude/`** is untracked: commit it or ignore it.
