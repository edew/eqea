# TODO

- **Frame rate on lavapipe.** The GPU timedemo is back (925 fps, ash 913),
  but on lavapipe (Xvfb) wgpu gives 233 fps against ash's 361. The main
  thread is now bound by the QVM interpreter (`VM_CallInterpreted`, ~35%).
- **`cstr_at` is unsound.** `q3core::cstr_raw::cstr_at(*const c_char)` is a
  safe fn that dereferences any pointer it is given; `cfmt!` reads `%s`
  arguments through it. Make the print macros take `&CStr` for `%s` (call
  sites pass `c"..."` or a `&CStr`, not `.as_ptr()`) and delete it.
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
