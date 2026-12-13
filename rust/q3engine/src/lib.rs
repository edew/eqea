//! The engine above qcommon, the client and the server: what common.c's
//! Com_Init, Com_Frame and Com_Error did that reaches into the client and the
//! server (qcommon cannot name them), calling q3cl and q3sv directly.
//!
//! An engine with no client (`dedicated`: q3ded, q3sim, a fleet's server)
//! is what the null client (code/null) was: its calls are skipped here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals)]

#[macro_use]
extern crate q3shared;
#[macro_use]
extern crate qcommon;

use q3shared::error::{catch_result, ComError, ComResult};
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;
use q3shared::cvar::CvarCell;
use q3shared::q_shared::{bytes, cstr, COM_DefaultExtension, Q_strncpyz};
use q3shared::{c, c_ftoi};

use qcommon::cmd::*;
use qcommon::common::*;
use qcommon::cvar::*;
use qcommon::files::*;
use qcommon::host::{hooks, is_dedicated, platform, set_hooks, Hooks};
use qcommon::net_chan::Netchan_Init;
use qcommon::vm::VM_Init;

pub use qcommon::common::{Com_FrameNumber, Com_Outputs, Outputs};

/// Runs `f` (Com_Init's or Com_Frame's body) and handles an error it
/// returns or raises. Returns whether there was one.
fn com_run_frame(f: impl FnOnce() -> ComResult<()>) -> bool {
    match catch_result(f) {
        Ok(()) => false,
        Err(e) => {
            com_handle_error(e);
            true
        }
    }
}

/// What common.c's Com_Error did after the message: both client and
/// server can use this, and it will do the apropriate things. Runs once the
/// error has unwound to Com_Init or Com_Frame, so nothing below them still
/// holds the server's or client's state. Returns for ERR_DROP,
/// ERR_DISCONNECT and ERR_SERVERDISCONNECT; quits for ERR_FATAL.
fn com_handle_error(e: ComError) {
    let mut code = e.code;
    // when we are running automated scripts, make sure we know if anything
    // failed
    if com_buildScript.try_get().is_some_and(|c| c.integer() != 0) {
        code = ERR_FATAL;
    }

    let previous = st().error_message.clone().unwrap_or_default();
    if com_errorEntered.load(Relaxed) {
        platform().error(&va!(c"recursive error after: %s", previous));
    }
    com_errorEntered.store(true, Relaxed);

    // if we are getting a solid stream of ERR_DROP, do an ERR_FATAL
    let current_time = platform().milliseconds();
    {
        let mut c = st();
        if current_time.wrapping_sub(c.last_error_time) < 100 {
            c.error_count += 1;
            if c.error_count > 3 {
                code = ERR_FATAL;
            }
        } else {
            c.error_count = 0;
        }
        c.last_error_time = current_time;
    }

    // the C's vsnprintf into com_errorMessage: the message was formatted
    // into a buffer of the same size
    let message = e.message;
    st().error_message = Some(message.clone());

    // an error while handling this one is a recursive error
    let handled = catch_result(|| -> ComResult<()> {
        // make sure we can get at our local stuff
        FS_PureServerSetLoadedPaks(c"", c"")?;

        if code != ERR_DISCONNECT {
            Cvar_Set(c"com_errorMessage", &message)?;
        }

        if code == ERR_SERVERDISCONNECT {
            cl::disconnect(true)?;
            cl::flush_memory()?;
        } else if code == ERR_DROP || code == ERR_DISCONNECT {
            com_printf!(c!("********************\nERROR: %s\n********************\n"), message);
            q3sv::host::shutdown(Some(&va!(c"Server crashed: %s\n", message)))?;
            cl::disconnect(true)?;
            cl::flush_memory()?;
        } else {
            cl::shutdown()?;
            q3sv::host::shutdown(Some(&va!(c"Server fatal crashed: %s\n", message)))?;
            Com_Shutdown()?;
            sys_error(&message);
        }
        Ok(())
    });
    if handled.is_err() {
        platform().error(&va!(c"recursive error after: %s", message));
    }
    com_errorEntered.store(false, Relaxed);
}

/// Both client and server can use this, and it will do the apropriate
/// things.
pub fn Com_Quit_f() -> ComResult<()> {
    // a replay that was asked to go live (+replay, journal_seek) has reached
    // the quit that ended the recording: it does not quit, it goes live here
    // (the journal notes each quit, and the ones that did not happen)
    if !com_errorEntered.load(Relaxed) && !qcommon::host::journal::quit_proceeds() {
        return Ok(());
    }
    // don't try to shutdown if we are in a recursive error
    if !com_errorEntered.load(Relaxed) {
        q3sv::host::shutdown(Some(c"Server quit\n"))?;
        cl::shutdown()?;
        Com_Shutdown()?;
        FS_Shutdown(true)?;
    }
    platform().quit()
}



fn com_write_cdkey(filename: &CStr, ikey: &CStr) -> ComResult<()> {
    let mut key = [0 as c_char; 17];

    let path = q3key_path(filename);

    Q_strncpyz(&mut key, ikey);

    if !CL_CDKeyValidate(&cstr(&key), None) {
        return Ok(());
    }

    let f = FS_SV_FOpenFileWrite(&path)?;
    if f == 0 {
        com_printf!(c!("Couldn't write %s.\n"), filename);
        return Ok(());
    }

    FS_Write(&bytes(&key[..16]), f)?;

    fs_printf!(f, c!("%s"), c!("\n// generated by quake, do not modify\r\n"))?;
    fs_printf!(f, c!("%s"), c!("// Do not give this file to ANYONE.\r\n"))?;
    fs_printf!(f, c!("%s"), c!("// id Software and Activision will NOT ask you to send this file to them.\r\n"),)?;

    FS_FCloseFile(f)?;
    Ok(())
}

/// Com_Init. `dedicated`: this engine has no client (q3ded, q3sim, a
/// fleet's server): the null client's, and its cd key
pub fn Com_Init(command_line: &CStr, dedicated: bool) {
    Com_SetDedicated(dedicated);
    set_hooks(client_hooks());
    com_printf!(c!("%s\n"), VERSION_LINE);

    if com_run_frame(|| com_init_body(command_line)) {
        sys_error(c"Error during initialization");
    }
}

fn com_init_body(command_line: &CStr) -> ComResult<()> {
    // do this before anything else decides to push events
    Com_InitPushEvent();

    Cvar_Init()?;

    // prepare enough of the subsystems to handle cvar and command buffer
    // management
    Com_ParseCommandLine(command_line);

    Cbuf_Init();

    Cmd_Init();

    // override anything from the config files with command line args
    Com_StartupVariable(None)?;

    // get the developer cvar set as early as possible
    Com_StartupVariable(Some(c"developer"))?;

    // done early so bind command exists
    cl::init_key_commands();

    FS_InitFilesystem()?;

    qcommon::journal::Com_InitJournaling()?;

    Cbuf_AddText(c"exec default.cfg\n");

    // skip the q3config.cfg if "safe" is on the command line
    if Com_SafeMode() == 0 {
        Cbuf_AddText(c"exec q3config.cfg\n");
    }

    Cbuf_AddText(c"exec autoexec.cfg\n");

    Cbuf_Execute()?;

    // override anything from the config files with command line args
    Com_StartupVariable(None)?;

    // get dedicated here for proper hunk megs initialization
    if is_dedicated() {
        com_dedicated.set(Some(Cvar_Get(c"dedicated", c"1", CVAR_ROM)?));
    } else {
        com_dedicated.set(Some(Cvar_Get(c"dedicated", c"0", CVAR_LATCH)?));
    }

    // if any archived cvars are modified after this, we will trigger a
    // writing of the config file
    cvar_modifiedFlags.fetch_and(!CVAR_ARCHIVE, Relaxed);

    //
    // init commands and vars
    //
    com_maxfps.set(Some(Cvar_Get(c"com_maxfps", c"85", CVAR_ARCHIVE)?));
    com_blood.set(Some(Cvar_Get(c"com_blood", c"1", CVAR_ARCHIVE)?));

    com_developer.set(Some(Cvar_Get(c"developer", c"0", CVAR_TEMP)?));
    com_logfile.set(Some(Cvar_Get(c"logfile", c"0", CVAR_TEMP)?));

    com_timescale.set(Some(Cvar_Get(c"timescale", c"1", CVAR_CHEAT | CVAR_SYSTEMINFO)?));
    com_fixedtime.set(Some(Cvar_Get(c"fixedtime", c"0", CVAR_CHEAT)?));
    com_showtrace.set(Some(Cvar_Get(c"com_showtrace", c"0", CVAR_CHEAT)?));
    com_dropsim.set(Some(Cvar_Get(c"com_dropsim", c"0", CVAR_CHEAT)?));
    com_speeds.set(Some(Cvar_Get(c"com_speeds", c"0", 0)?));
    com_timedemo.set(Some(Cvar_Get(c"timedemo", c"0", CVAR_CHEAT)?));
    com_cameraMode.set(Some(Cvar_Get(c"com_cameraMode", c"0", CVAR_CHEAT)?));
    com_statehash.set(Some(Cvar_Get(c"com_statehash", c"0", 0)?));

    cl_paused.set(Some(Cvar_Get(c"cl_paused", c"0", CVAR_ROM)?));
    sv_paused.set(Some(Cvar_Get(c"sv_paused", c"0", CVAR_ROM)?));
    com_sv_running.set(Some(Cvar_Get(c"sv_running", c"0", CVAR_ROM)?));
    com_cl_running.set(Some(Cvar_Get(c"cl_running", c"0", CVAR_ROM)?));
    com_buildScript.set(Some(Cvar_Get(c"com_buildScript", c"0", 0)?));

    com_introPlayed.set(Some(Cvar_Get(c"com_introplayed", c"0", CVAR_ARCHIVE)?));

    if com_developer.try_get().is_some_and(|c| c.integer() != 0) {
        Cmd_AddCommand(c"error", Com_Error_f);
        Cmd_AddCommand(c"crash", Com_Crash_f);
        Cmd_AddCommand(c"freeze", Com_Freeze_f);
    }
    Cmd_AddCommand(c"quit", Com_Quit_f);
    Cmd_AddCommand(c"writeconfig", Com_WriteConfig_f);

    com_version.set(Some(Cvar_Get(c"version", VERSION_LINE, CVAR_ROM | CVAR_SERVERINFO)?));

    platform().init();
    Netchan_Init(Com_Milliseconds() & 0xffff)?; // pick a port value that should be nice and random
    VM_Init()?;
    q3sv::host::init()?;

    com_dedicated.get().set_modified(false);
    if com_dedicated.get().integer() == 0 {
        cl::init()?;
    }

    // set com_frameTime so that if a map is started on the command line it
    // will still be able to count on com_frameTime being random enough for
    // a serverid
    com_frameTime.store(Com_Milliseconds(), Relaxed);

    // add + commands from command line
    if Com_AddStartupCommands() == 0 {
        // if the user didn't give any commands, run default action
        if com_dedicated.get().integer() == 0 {
            Cbuf_AddText(c"cinematic idlogo.RoQ\n");
            if com_introPlayed.get().integer() == 0 {
                Cvar_Set(com_introPlayed.get().name(), c"1")?;
                Cvar_Set(c"nextmap", c"cinematic intro.RoQ")?;
            }
        }
    }

    // start in full screen ui mode
    Cvar_Set(c"r_uiFullScreen", c"1")?;

    cl::start_hunk_users()?;

    // make sure single player is off by default
    Cvar_Set(c"ui_singlePlayerActive", c"0")?;

    com_fullyInitialized.store(true, Relaxed);
    com_printf!(c!("--- Common Initialization Complete ---\n"));
    Ok(())
}

pub fn Com_WriteConfigToFile(filename: &CStr) -> ComResult<()> {
    let f = FS_FOpenFileWrite(filename)?;
    if f == 0 {
        com_printf!(c!("Couldn't write %s.\n"), filename);
        return Ok(());
    }

    fs_printf!(f, c!("%s"), c!("// generated by quake, do not modify\n"))?;
    cl::key_write_bindings(f)?;
    Cvar_WriteVariables(f)?;
    FS_FCloseFile(f)?;
    Ok(())
}

/// Writes key bindings and archived cvars to config file if modified
pub fn Com_WriteConfiguration() -> ComResult<()> {
    // if we are quiting without fully initializing, make sure we don't
    // write out anything
    if !com_fullyInitialized.load(Relaxed) {
        return Ok(());
    }

    if cvar_modifiedFlags.load(Relaxed) & CVAR_ARCHIVE == 0 {
        return Ok(());
    }
    cvar_modifiedFlags.fetch_and(!CVAR_ARCHIVE, Relaxed);

    Com_WriteConfigToFile(c"q3config.cfg")?;

    if !is_dedicated() {
        let fs = Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?.string();
        let key = cl_cdkey();
        let unique = cl::ui_uses_unique_cd_key()?;
        if unique && !fs.as_bytes().is_empty() {
            com_write_cdkey(&fs, &cstr(&key[16..]))?;
        } else {
            com_write_cdkey(c"baseq3", &cstr(&key))?;
        }
    }
    Ok(())
}

/// Write the config file to a specific name
pub fn Com_WriteConfig_f() -> ComResult<()> {
    let mut filename = [0 as c_char; q3types::MAX_QPATH as usize];

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: writeconfig <filename>\n"));
        return Ok(());
    }

    Q_strncpyz(&mut filename, &Cmd_Argv(1));
    COM_DefaultExtension(&mut filename, c".cfg");
    com_printf!(c!("Writing %s.\n"), filename);
    Com_WriteConfigToFile(&cstr(&filename))?;
    Ok(())
}

pub fn Com_ModifyMsec(mut msec: c_int) -> c_int {
    // modify time for debugging values
    if com_fixedtime.get().integer() != 0 {
        msec = com_fixedtime.get().integer();
    } else if com_timescale.get().value() != 0.0 || com_cameraMode.get().integer() != 0 {
        msec = c_ftoi(msec as f32 * com_timescale.get().value());
    }

    // don't let it scale below 1 msec
    if msec < 1 && com_timescale.get().value() != 0.0 {
        msec = 1;
    }

    let clamp_time = if com_dedicated.get().integer() != 0 {
        // dedicated servers don't want to clamp for a much longer period,
        // because it would mess up all the client's views of time.
        if msec > 500 {
            com_printf!(c!("Hitch warning: %i msec frame time\n"), msec);
        }
        5000
    } else if com_sv_running.get().integer() == 0 {
        // clients of remote servers do not want to clamp time, because it
        // would skew their view of the server's time temporarily
        5000
    } else {
        // for local single player gaming we may want to clamp the time to
        // prevent players from flying off edges when something hitches.
        200
    };

    if msec > clamp_time {
        msec = clamp_time;
    }

    msec
}

/// Com_Frame
pub fn Com_Frame() {
    // true when an ERR_DROP was thrown
    com_run_frame(com_frame_body);
}

fn com_frame_body() -> ComResult<()> {
    let mut time_before_first_events = 0;
    let mut time_before_server = 0;
    let mut time_before_events = 0;
    let mut time_before_client = 0;
    let mut time_after = 0;

    // write config file if anything changed
    Com_WriteConfiguration()?;

    //
    // main event loop
    //
    if com_speeds.get().integer() != 0 {
        time_before_first_events = platform().milliseconds();
    }

    // we may want to spin here if things are going too fast
    let min_msec =
        if com_dedicated.get().integer() == 0 && com_maxfps.get().integer() > 0 && com_timedemo.get().integer() == 0 {
            1000 / com_maxfps.get().integer()
        } else {
            1
        };
    let mut msec;
    loop {
        let frame_time = q3cl::events::Com_EventLoop()?;
        com_frameTime.store(frame_time, Relaxed);
        {
            let mut c = st();
            if c.frame_last_time > frame_time {
                c.frame_last_time = frame_time; // possible on first frame
            }
            msec = frame_time - c.frame_last_time;
        }
        if msec >= min_msec {
            break;
        }
    }
    Cbuf_Execute()?;

    st().frame_last_time = com_frameTime.load(Relaxed);

    // mess with msec if needed
    msec = Com_ModifyMsec(msec);

    //
    // server side
    //
    if com_speeds.get().integer() != 0 {
        time_before_server = platform().milliseconds();
    }

    q3sv::host::frame(msec)?;

    // if "dedicated" has been modified, start up or shut down the client
    // system. Do this after the server may have started, but before the
    // client tries to auto-connect
    if com_dedicated.get().modified() {
        // get the latched value
        Cvar_Get(c"dedicated", c"0", 0)?;
        com_dedicated.get().set_modified(false);
        if com_dedicated.get().integer() == 0 {
            cl::init()?;
        } else {
            cl::shutdown()?;
        }
    }

    //
    // client system
    //
    if com_dedicated.get().integer() == 0 {
        // run event loop a second time to get server to client packets
        // without a frame of latency
        if com_speeds.get().integer() != 0 {
            time_before_events = platform().milliseconds();
        }
        q3cl::events::Com_EventLoop()?;
        Cbuf_Execute()?;

        // client side
        if com_speeds.get().integer() != 0 {
            time_before_client = platform().milliseconds();
        }

        // a replay on its way to the time it goes live at: the client does all
        // it does but shows and plays nothing (the renderer's back end, the mixer)
        q3shared::CATCHING_UP.store(qcommon::host::journal::catching_up(), Relaxed);
        cl::frame(msec)?;

        if com_speeds.get().integer() != 0 {
            time_after = platform().milliseconds();
        }
    }

    //
    // report timing information
    //
    if com_speeds.get().integer() != 0 {
        let all = time_after - time_before_server;
        let mut sv = time_before_events - time_before_server;
        let ev = time_before_server - time_before_first_events + time_before_client - time_before_events;
        let mut cl = time_after - time_before_client;
        let (gm, rf, bk) = (time_game.load(Relaxed), time_frontend.load(Relaxed), time_backend.load(Relaxed));
        sv -= gm;
        cl -= rf + bk;

        let frame_number = st().frame_number;
        com_printf!(
            c!("frame:%i all:%3i sv:%3i ev:%3i cl:%3i gm:%3i rf:%3i bk:%3i\n"),
            frame_number,
            all,
            sv,
            ev,
            cl,
            gm,
            rf,
            bk,
        );
    }

    //
    // trace optimization tracking
    //
    Com_ShowTrace();

    if com_statehash.get().integer() != 0 {
        let out = Outputs {
            frame: st().frame_number,
            time: com_frameTime.load(Relaxed),
            server_hash: q3sv::host::state_hash(),
            client_hash: if is_dedicated() { 0 } else { q3cl::host::state_hash() },
        };
        Com_SetOutputs(out);
        let line = CString::new(format!(
            "statehash {} {} {:016x} {:016x}\n",
            out.frame, out.time, out.server_hash, out.client_hash
        ))
        .unwrap_or_default();
        // straight to the tty: the console would draw it on every frame
        platform().print(&line);
        // 2: and what changed since the last frame, field by field
        if com_statehash.get().integer() >= 2 {
            let frame = out.frame;
            for (who, dump) in [("server", q3sv::host::state_dump()), ("client", if is_dedicated() { Vec::new() } else { q3cl::host::state_dump() })] {
                let lines = DELTAS.with(|d| d[(who == "client") as usize].step(dump));
                for l in lines {
                    platform().print(&CString::new(format!("statedelta {frame} {who} {l}\n")).unwrap_or_default());
                }
            }
        }
    }

    // a replay went live (or the engine was put back to an earlier copy of
    // itself): the sound device has gone on while the engine was elsewhere.
    // (The keys stay as the journal has them: letting them go would be an
    // event the journal lacks.)
    if qcommon::host::journal::take_went_live() && !is_dedicated() {
        q3cl::host::went_live();
    }

    st().frame_number += 1;
    Ok(())
}

q3shared::global! {
    /// `com_statehash 2`: the last frame's server and client fields
    static DELTAS: [q3core::dump::Delta; 2] = Default::default();
}

/// The server's and the client's state as named fields (what `com_statehash
/// 2` prints the changes of); the client's is empty on a dedicated engine
pub fn state_dumps() -> (Vec<(String, String)>, Vec<(String, String)>) {
    (q3sv::host::state_dump(), if is_dedicated() { Vec::new() } else { q3cl::host::state_dump() })
}

/// Sys_Error: the client shuts down first (the platform's Sys_Error used to
/// do it)
fn sys_error(msg: &CStr) -> ! {
    if !is_dedicated() {
        let _ = cl::shutdown();
    }
    platform().error(msg)
}

/// What the client does that the engine below it calls into: the
/// functions of q3cl, or nothing on a dedicated engine (the null client)
mod cl {
    use super::*;
    pub fn init() -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::init() }
    }
    pub fn shutdown() -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::shutdown() }
    }
    pub fn frame(msec: c_int) -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::frame(msec) }
    }
    pub fn disconnect(show_main_menu: bool) -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::disconnect(show_main_menu) }
    }
    pub fn flush_memory() -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::flush_memory() }
    }
    pub fn init_key_commands() {
        if !is_dedicated() {
            q3cl::host::init_key_commands()
        }
    }
    pub fn start_hunk_users() -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::start_hunk_users() }
    }
    pub fn key_write_bindings(f: q3types::fileHandle_t) -> ComResult<()> {
        if is_dedicated() { Ok(()) } else { q3cl::host::key_write_bindings(f) }
    }
    pub fn ui_uses_unique_cd_key() -> ComResult<bool> {
        if is_dedicated() { Ok(false) } else { q3cl::host::ui_uses_unique_cd_key() }
    }
}

/// What qcommon and q3sv call up into the client: its functions, or what
/// the null client did (nothing; a dedicated server still takes the game's
/// console commands)
fn client_hooks() -> Hooks {
    if is_dedicated() {
        Hooks { unknown_command, ..Hooks::NONE }
    } else {
        Hooks {
            console_print: q3cl::host::console_print,
            clear_sound_buffer: q3cl::host::clear_sound_buffer,
            unknown_command,
            map_loading: q3cl::host::map_loading,
            shutdown_all: q3cl::host::shutdown_all,
            disconnect: q3cl::host::disconnect,
        }
    }
}

/// What Cmd_ExecuteString does with a command no handler or cvar took: the
/// cgame's, the game's, the ui's, then it is sent to the server
fn unknown_command(text: &CStr) -> ComResult<()> {
    let running = |c: &CvarCell| c.try_get().is_some_and(|c| c.integer() != 0);
    let client = !is_dedicated();
    if client && running(&com_cl_running) && q3cl::host::game_command()? {
        return Ok(());
    }
    if running(&com_sv_running) && q3sv::host::game_command()? {
        return Ok(());
    }
    if client && running(&com_cl_running) && q3cl::host::ui_game_command()? {
        return Ok(());
    }
    // send it as a server command if we are connected; usually a chat
    // message
    if client {
        q3cl::host::forward_command_to_server(text)
    } else {
        Ok(())
    }
}
