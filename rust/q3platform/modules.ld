/* The native game modules' writable globals, gathered per module crate
   (q3platform::modules): VM_Create puts a module's back to their values at
   startup, as id's dlclose and the next dlopen of the .so did. Rust puts
   every global in a section of its own named after its symbol (v0
   "_R...Cs<hash>_6q3game4game...", legacy "_ZN6q3game4game..."), so the
   crate is in the section's name. INSERT keeps the linker's default
   script. A crate the executable does not link (q3ded's cgame and ui) has
   empty ranges. The crates: q3game, q3game_mp, q3cgame, q3cgame_mp, q3ui,
   q3ui_mp (native_module! in q3platform/src/modules.rs names them). */
SECTIONS
{
  .q3mod.data : ALIGN(64)
  {
    q3mod_q3game_data_start = .;
    *(.data._R*_6q3game[0-9]* .data._ZN6q3game[0-9]* .data.rel._R*_6q3game[0-9]* .data.rel._ZN6q3game[0-9]* .data.rel.local._R*_6q3game[0-9]* .data.rel.local._ZN6q3game[0-9]*)
    q3mod_q3game_data_end = .;
    q3mod_q3game_mp_data_start = .;
    *(.data._R*_9q3game_mp[0-9]* .data._ZN9q3game_mp[0-9]* .data.rel._R*_9q3game_mp[0-9]* .data.rel._ZN9q3game_mp[0-9]* .data.rel.local._R*_9q3game_mp[0-9]* .data.rel.local._ZN9q3game_mp[0-9]*)
    q3mod_q3game_mp_data_end = .;
    q3mod_q3cgame_data_start = .;
    *(.data._R*_7q3cgame[0-9]* .data._ZN7q3cgame[0-9]* .data.rel._R*_7q3cgame[0-9]* .data.rel._ZN7q3cgame[0-9]* .data.rel.local._R*_7q3cgame[0-9]* .data.rel.local._ZN7q3cgame[0-9]*)
    q3mod_q3cgame_data_end = .;
    q3mod_q3cgame_mp_data_start = .;
    *(.data._R*_10q3cgame_mp[0-9]* .data._ZN10q3cgame_mp[0-9]* .data.rel._R*_10q3cgame_mp[0-9]* .data.rel._ZN10q3cgame_mp[0-9]* .data.rel.local._R*_10q3cgame_mp[0-9]* .data.rel.local._ZN10q3cgame_mp[0-9]*)
    q3mod_q3cgame_mp_data_end = .;
    q3mod_q3ui_data_start = .;
    *(.data._R*_4q3ui[0-9]* .data._ZN4q3ui[0-9]* .data.rel._R*_4q3ui[0-9]* .data.rel._ZN4q3ui[0-9]* .data.rel.local._R*_4q3ui[0-9]* .data.rel.local._ZN4q3ui[0-9]*)
    q3mod_q3ui_data_end = .;
    q3mod_q3ui_mp_data_start = .;
    *(.data._R*_7q3ui_mp[0-9]* .data._ZN7q3ui_mp[0-9]* .data.rel._R*_7q3ui_mp[0-9]* .data.rel._ZN7q3ui_mp[0-9]* .data.rel.local._R*_7q3ui_mp[0-9]* .data.rel.local._ZN7q3ui_mp[0-9]*)
    q3mod_q3ui_mp_data_end = .;
  }
}
INSERT AFTER .data;

SECTIONS
{
  .q3mod.bss : ALIGN(64)
  {
    q3mod_q3game_bss_start = .;
    *(.bss._R*_6q3game[0-9]* .bss._ZN6q3game[0-9]*)
    q3mod_q3game_bss_end = .;
    q3mod_q3game_mp_bss_start = .;
    *(.bss._R*_9q3game_mp[0-9]* .bss._ZN9q3game_mp[0-9]*)
    q3mod_q3game_mp_bss_end = .;
    q3mod_q3cgame_bss_start = .;
    *(.bss._R*_7q3cgame[0-9]* .bss._ZN7q3cgame[0-9]*)
    q3mod_q3cgame_bss_end = .;
    q3mod_q3cgame_mp_bss_start = .;
    *(.bss._R*_10q3cgame_mp[0-9]* .bss._ZN10q3cgame_mp[0-9]*)
    q3mod_q3cgame_mp_bss_end = .;
    q3mod_q3ui_bss_start = .;
    *(.bss._R*_4q3ui[0-9]* .bss._ZN4q3ui[0-9]*)
    q3mod_q3ui_bss_end = .;
    q3mod_q3ui_mp_bss_start = .;
    *(.bss._R*_7q3ui_mp[0-9]* .bss._ZN7q3ui_mp[0-9]*)
    q3mod_q3ui_mp_bss_end = .;
  }
}
INSERT AFTER .bss;
