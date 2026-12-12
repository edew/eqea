//! cl_main.c: the client main loop. Reliable commands, demo recording and
//! playback, connecting (challenge, connect, authorization, the motd),
//! downloads, the connectionless packets (server lists, info and status
//! responses), pings, CL_Frame, the renderer's import table, CL_Init and
//! CL_Shutdown. The client's state (`cls`, `cl`, `clc`, `re`, the ping and
//! server status lists) is types.rs's `ClState`; the client cvars are here.
//!
//! The entry points the host calls (CL_Init, CL_Shutdown, CL_Frame,
//! CL_Disconnect, CL_FlushMemory, CL_MapLoading, CL_ShutdownAll,
//! CL_PacketEvent, CL_StartHunkUsers, CL_CDKeyValidate,
//! CL_ForwardCommandToServer) and the console commands (`CL_*_f`, CmdFn) take
//! no state: they enter it (lib.rs) and pass it down. What other client files
//! call takes `cl: &mut ClState` or, if it can come back into the client,
//! `g: &mut ClGuard` (the lower-case `disconnect`, `flush_memory`,
//! `start_hunk_users`, `shutdown_all` are the host entry points' bodies).
//!
//! Ported line for line. The int/float mixes keep the C's conversions
//! (`(int)` of a float through c_ftoi); BigShort is ShortSwap (x86).
//!
//! Found in the C (bounds the port stops at):
//! - CL_Record_f's automatic name passes the 64-byte static demoName to
//!   CL_DemoFilename, whose Com_sprintf is told the buffer is MAX_OSPATH
//!   bytes: Q_strncpyz's strncpy zero-fills 4095 bytes, far past demoName.
//!   The port formats the name as a string and copies it into demoName
//!   (same bytes in demoName).
//! - CL_ReadDemoMessage takes any negative length other than -1 from the
//!   file and hands it to FS_Read, which reads to the end of the file into
//!   the 16K stack buffer. The port treats it as a truncated file ("Demo
//!   file was truncated.").
//! - CL_RequestMotd's challenge shifts rand() left by 16 (signed overflow);
//!   the port wraps, as gcc's code does. Its two rand() calls are taken
//!   left to right.
//! - CL_Setenv_f strcat's the arguments into a 1024-byte buffer with no
//!   bound; the port stops at the buffer (cut, terminated). It then
//!   putenv's that stack buffer, leaving the environment pointing into a
//!   dead frame; the port sets the variable (the environment keeps a copy).
//! - CL_Rcon_f strcat's the password and the command line into a 1024-byte
//!   buffer with no bound; the port stops at the buffer. When the address
//!   in rconAddress doesn't resolve, `to` is uninitialised (but type
//!   NA_BAD); the port's is zeroed.
//! - CL_CheckForResend copies "connect \"" + userinfo + "\"" into a
//!   MAX_INFO_STRING buffer: a userinfo longer than 1013 characters
//!   overruns it. The port sends the first 1013.
//! - CL_ServersResponsePacket looks for "EOT" in the three bytes after the
//!   last address, which may be past the message (still inside its buffer;
//!   the port reads 0 past msg->maxsize). Its addresses go to
//!   globalServers[count] with no check that count >= 0 (it is -1 only
//!   before the reset at the top), and to globalServerAddresses with the
//!   bound checked once before the loop: the port stops at both arrays'
//!   ends.
//! - CL_ServerInfoPacket strncat's "\n" to a 1023-character info string in
//!   a MAX_INFO_STRING buffer (one byte past it); the port's buffer has the
//!   extra byte, so it prints what the C prints.
//! - CL_GlobalServers_f sprintf's the protocol and keywords into a
//!   1024-byte buffer with no bound (the port stops at the buffer), then
//!   passes the command as NET_OutOfBandPrint's format: a '%' conversion in
//!   a keyword reads arguments that aren't there. The port passes it as
//!   the format when every '%' is a "%%", and through "%s" otherwise.
//! - CL_ConnectionlessPacket's "connectResponse from a different address"
//!   passes NET_AdrToString twice to one Com_Printf: both return its one
//!   static buffer, so the line shows whichever call ran last. gcc
//!   evaluates the arguments right to left (the sender's address, twice);
//!   the port prints the sender's address twice.
//! - CL_GetPing and CL_GetPingInfo index cl_pinglist
//!   with the UI's n unchecked; the port treats an n outside it as an empty
//!   slot.
//! - CL_UpdateVisiblePings_f walks the server list to its count with no
//!   check against the array; the port stops at the array's end.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::{ComResult, OrRaise};
use q3shared::libc::{c_atoi, c_rand};
use q3shared::modules::{CinUpload, RefImport};
use q3shared::q_shared::{
    bytes, cstr, Info_SetValueForKey, Info_ValueForKey, Q_strcat, Q_stricmp, Q_strncmp, Q_strncpyz, ShortSwap,
};
use q3shared::{c_ftoi, cvar::CvarRef};
use qcommon::cmd::{
    Cbuf_AddText, Cbuf_Execute, Cbuf_ExecuteText, Cmd_AddCommand, Cmd_AddCommandRaw, Cmd_Argc, Cmd_Args, Cmd_Argv,
    Cmd_Cmd, Cmd_RemoveCommand, Cmd_TokenizeString,
};
use qcommon::common::{
    cl_cdkey, cl_paused, com_cl_running, com_sv_running, com_timescale, com_version, demo_protocols, sv_paused,
    Com_EventLoop, Com_Milliseconds, Info_Print,
};
use qcommon::cvar::{
    cvar_modifiedFlags, Cvar_Get, Cvar_InfoString, Cvar_Set, Cvar_Set2, Cvar_SetValue, Cvar_VariableIntegerValue,
    Cvar_VariableString, Cvar_VariableStringBuffer, Cvar_VariableValue,
};
use qcommon::files::{
    FileHandle, FS_ClearPakReferences, FS_ComparePaks, FS_ConditionalRestart, FS_FCloseFile, FS_FOpenFileRead, FS_FOpenFileWrite,
    FS_FileSize, FS_LoadedPakNames, FS_Read, FS_ReferencedPakNames, FS_ReferencedPakPureChecksums, FS_Restart,
    FS_Write,
};
use qcommon::cm::load::CM_ClearMap;
use qcommon::host::{platform, renderer, server};
use qcommon::msg::{
    MSG_BeginReadingOOB, MSG_Bitstream, MSG_Init, MSG_ReadLong, MSG_ReadString, MSG_ReadStringLine, MSG_WriteBigString,
    MSG_WriteByte, MSG_WriteDeltaEntity, MSG_WriteLong, MSG_WriteShort,
};
use qcommon::net_chan::{
    NET_AdrToString, NET_CompareAdr, NET_CompareBaseAdr, NET_IsLocalAddress, NET_OutOfBandData, NET_SendPacket,
    NET_StringToAdr, Netchan_Setup,
};
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_cgame::{CL_InitCGame, CL_SetCGameTime, CL_ShutdownCGame};
use crate::cl_cin::{CL_PlayCinematic_f, SCR_RunCinematic, SCR_StopCinematic};
use crate::cl_console::{Con_Close, Con_Init, Con_RunConsole, CON};
use crate::cl_input::{cl_anglespeedkey, cl_pitchspeed, cl_run, cl_yawspeed, CL_InitInput, CL_SendCmd, CL_WritePacket};
use crate::cl_keys::KEYS;
use crate::cl_net_chan::CL_Netchan_Process;
use crate::cl_parse::{config_string, CL_ParseServerMessage};
use crate::cl_scrn::{cl_timegraph, SCR_DebugGraph, SCR_Init, SCR_UpdateScreen};
use crate::cl_ui::{CL_InitUI, CL_ShutdownUI};
use crate::shared::*;
use crate::snd_dma::{
    S_BeginRegistration, S_ClearSoundBuffer, S_DisableSounds, S_Init, S_Shutdown, S_StopAllSounds, S_Update,
};

pub static cl_nodelta: CvarCell = CvarCell::new();
pub static cl_debugMove: CvarCell = CvarCell::new();

pub static cl_noprint: CvarCell = CvarCell::new();
pub static cl_motd: CvarCell = CvarCell::new();

pub static rcon_client_password: CvarCell = CvarCell::new();
pub static rconAddress: CvarCell = CvarCell::new();

pub static cl_timeout: CvarCell = CvarCell::new();
pub static cl_maxpackets: CvarCell = CvarCell::new();
pub static cl_packetdup: CvarCell = CvarCell::new();
pub static cl_timeNudge: CvarCell = CvarCell::new();
pub static cl_showTimeDelta: CvarCell = CvarCell::new();
pub static cl_freezeDemo: CvarCell = CvarCell::new();

pub static cl_shownet: CvarCell = CvarCell::new();
pub static cl_showSend: CvarCell = CvarCell::new();
pub static cl_timedemo: CvarCell = CvarCell::new();
pub static cl_avidemo: CvarCell = CvarCell::new();
pub static cl_forceavidemo: CvarCell = CvarCell::new();

pub static cl_freelook: CvarCell = CvarCell::new();
pub static cl_sensitivity: CvarCell = CvarCell::new();

pub static cl_mouseAccel: CvarCell = CvarCell::new();
pub static cl_showMouseRate: CvarCell = CvarCell::new();

pub static m_pitch: CvarCell = CvarCell::new();
pub static m_yaw: CvarCell = CvarCell::new();
pub static m_forward: CvarCell = CvarCell::new();
pub static m_side: CvarCell = CvarCell::new();
pub static m_filter: CvarCell = CvarCell::new();

pub static cl_activeAction: CvarCell = CvarCell::new();

pub static cl_motdString: CvarCell = CvarCell::new();

pub static cl_allowDownload: CvarCell = CvarCell::new();
pub static cl_conXOffset: CvarCell = CvarCell::new();
pub static cl_inGameVideo: CvarCell = CvarCell::new();

pub static cl_serverStatusResendTime: CvarCell = CvarCell::new();

/// BigShort (x86: a swap)
#[inline]
fn BigShort(l: i16) -> i16 {
    ShortSwap(l)
}

/// The C's strcpy/strcat of `src` onto the string `dest` in a buffer of
/// `size` bytes, stopping at the bound where the C would overrun it (cut,
/// still terminated).
fn cat_bounded(dest: &mut Vec<u8>, src: &[u8], size: usize) {
    let room = size.saturating_sub(dest.len() + 1);
    dest.extend_from_slice(&src[..src.len().min(room)]);
}

/// Whether a string is safe to pass as a printf format: every '%' is "%%".
fn format_without_conversions(s: &[u8]) -> bool {
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%' {
            if s.get(i + 1) != Some(&b'%') {
                return false;
            }
            i += 1;
        }
        i += 1;
    }
    true
}

/// The length of the string in a buffer
fn len_of(buf: &[c_char]) -> usize {
    cstr(buf).to_bytes().len()
}

/// A string from bytes, cut at a NUL
fn cs_of(b: &[u8]) -> CString {
    CString::new(b.iter().copied().take_while(|&c| c != 0).collect::<Vec<u8>>()).unwrap_or_default()
}

/// NET_StringToAdr into `a`, which a failed lookup leaves as NA_BAD
fn string_to_adr(s: &CStr, a: &mut netadr_t) -> bool {
    match NET_StringToAdr(s) {
        Some(x) => {
            *a = x;
            true
        }
        None => {
            a.type_ = NA_BAD;
            false
        }
    }
}

/*
=======================================================================

CLIENT RELIABLE COMMAND COMMUNICATION

=======================================================================
*/

/*
======================
CL_AddReliableCommand

The given command will be transmitted to the server, and is gauranteed to
not have future usercmd_t executed before it is executed
======================
*/
pub fn CL_AddReliableCommand(cl: &mut ClState, cmd: &CStr) -> ComResult<()> {
    // if we would be losing an old command that hasn't been acknowledged,
    // we must drop the connection
    if cl.clc.reliableSequence.wrapping_sub(cl.clc.reliableAcknowledge) > MAX_RELIABLE_COMMANDS {
        return com_err!(ERR_DROP as c_int, c"Client command overflow".as_ptr());
    }
    cl.clc.reliableSequence = cl.clc.reliableSequence.wrapping_add(1);
    let index = (cl.clc.reliableSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    Q_strncpyz(&mut cl.clc.reliableCommands[index], cmd);
    Ok(())
}

/*
=======================================================================

CLIENT SIDE DEMO RECORDING

=======================================================================
*/

/*
====================
CL_WriteDemoMessage

Dumps the current net message, prefixed by the length
====================
*/
pub fn CL_WriteDemoMessage(cl: &mut ClState, msg: &mut msg_t, headerBytes: c_int) -> ComResult<()> {
    // write the packet sequence
    let mut len = cl.clc.serverMessageSequence;
    let mut swlen = LittleLong(len);
    FS_Write(&swlen.to_ne_bytes(), cl.clc.demofile)?;

    // skip the packet sequencing information
    len = msg.cursize.wrapping_sub(headerBytes);
    swlen = LittleLong(len);
    FS_Write(&swlen.to_ne_bytes(), cl.clc.demofile)?;
    let body = msg.data.get(headerBytes.max(0) as usize..msg.cursize.max(0) as usize).unwrap_or(&[]);
    FS_Write(body, cl.clc.demofile)?;
    Ok(())
}

/*
====================
CL_StopRecording_f

stop recording a demo
====================
*/
pub fn CL_StopRecord_f() -> ComResult<()> {
    let mut g = enter();
    stop_record(&mut g)
}

fn stop_record(cl: &mut ClState) -> ComResult<()> {
    if cl.clc.demorecording == 0 {
        com_printf!(c"Not recording a demo.\n".as_ptr());
        return Ok(());
    }

    // finish up
    let len: c_int = -1;
    FS_Write(&len.to_ne_bytes(), cl.clc.demofile)?;
    FS_Write(&len.to_ne_bytes(), cl.clc.demofile)?;
    FS_FCloseFile(cl.clc.demofile)?;
    cl.clc.demofile = 0;
    cl.clc.demorecording = qfalse;
    cl.clc.spDemoRecording = qfalse;
    com_printf!(c"Stopped demo.\n".as_ptr());
    Ok(())
}

/*
==================
CL_DemoFilename
==================
*/
pub fn CL_DemoFilename(mut number: c_int) -> CString {
    if !(0..=9999).contains(&number) {
        return c"demo9999.tga".to_owned();
    }

    let a = number / 1000;
    number -= a * 1000;
    let b = number / 100;
    number -= b * 100;
    let c = number / 10;
    number -= c * 10;
    let d = number;

    va!(c"demo%i%i%i%i", a, b, c, d)
}

/*
====================
CL_Record_f

record <demoname>

Begins recording a demo from the current position
====================
*/
pub fn CL_Record_f() -> ComResult<()> {
    let mut g = enter();
    let cl: &mut ClState = &mut g;
    let mut name = [0 as c_char; MAX_OSPATH as usize];
    let mut buf = msg_t::default();

    if Cmd_Argc() > 2 {
        com_printf!(c"record <demoname>\n".as_ptr());
        return Ok(());
    }

    if cl.clc.demorecording != 0 {
        if cl.clc.spDemoRecording == 0 {
            com_printf!(c"Already recording.\n".as_ptr());
        }
        return Ok(());
    }

    if cl.cls.state != CA_ACTIVE {
        com_printf!(c"You must be in a level to record.\n".as_ptr());
        return Ok(());
    }

    // sync 0 doesn't prevent recording, so not forcing it off .. everyone does g_sync 1 ; record ; g_sync 0 ..
    if Cvar_VariableValue(c"g_synchronousClients") == 0.0 {
        com_printf!(c"^3WARNING: You should set 'g_synchronousClients 1' for smoother demo recording\n".as_ptr());
    }

    if Cmd_Argc() == 2 {
        Q_strncpyz(&mut cl.demoName, &Cmd_Argv(1));
        com_sprintf!(&mut name, c"demos/%s.dm_%d", cstr(&cl.demoName), PROTOCOL_VERSION);
    } else {
        // scan for a free demo name
        let mut number = 0;
        while number <= 9999 {
            // CL_DemoFilename is told the buffer is MAX_OSPATH bytes (see
            // the module doc): format a name, then copy
            Q_strncpyz(&mut cl.demoName, &CL_DemoFilename(number));
            com_sprintf!(&mut name, c"demos/%s.dm_%d", cstr(&cl.demoName), PROTOCOL_VERSION);

            let len = FS_FileSize(cstr(&name))?;
            if len <= 0 {
                break; // file doesn't exist
            }
            number += 1;
        }
    }

    // open the demo file

    com_printf!(c"recording to %s.\n".as_ptr(), name.as_ptr());
    cl.clc.demofile = FS_FOpenFileWrite(cstr(&name))?;
    if cl.clc.demofile == 0 {
        com_printf!(c"ERROR: couldn't open.\n".as_ptr());
        return Ok(());
    }
    cl.clc.demorecording = qtrue;
    if Cvar_VariableValue(c"ui_recordSPDemo") != 0.0 {
        cl.clc.spDemoRecording = qtrue;
    } else {
        cl.clc.spDemoRecording = qfalse;
    }

    cl.clc.demoName = cl.demoName;

    // don't start saving messages until a non-delta compressed message is received
    cl.clc.demowaiting = qtrue;

    // write out the gamestate message
    MSG_Init(&mut buf, MAX_MSGLEN as c_int);
    MSG_Bitstream(&mut buf);

    // NOTE, MRE: all server->client messages now acknowledge
    MSG_WriteLong(&mut buf, cl.clc.reliableSequence)?;

    MSG_WriteByte(&mut buf, svc_gamestate as c_int)?;
    MSG_WriteLong(&mut buf, cl.clc.serverCommandSequence)?;

    // configstrings
    for i in 0..MAX_CONFIGSTRINGS as usize {
        if cl.cl.gameState.stringOffsets[i] == 0 {
            continue;
        }
        let s = config_string(&cl.cl.gameState, i);
        MSG_WriteByte(&mut buf, svc_configstring as c_int)?;
        MSG_WriteShort(&mut buf, i as c_int)?;
        MSG_WriteBigString(&mut buf, &s)?;
    }

    // baselines
    let nullstate = entityState_t::default();
    for i in 0..MAX_GENTITIES as usize {
        let ent = &cl.cl.entityBaselines[i];
        if ent.number == 0 {
            continue;
        }
        MSG_WriteByte(&mut buf, svc_baseline as c_int)?;
        MSG_WriteDeltaEntity(&mut buf, Some(&nullstate), Some(ent), true)?;
    }

    MSG_WriteByte(&mut buf, svc_EOF as c_int)?;

    // finished writing the gamestate stuff

    // write the client num
    MSG_WriteLong(&mut buf, cl.clc.clientNum)?;
    // write the checksum feed
    MSG_WriteLong(&mut buf, cl.clc.checksumFeed)?;

    // finished writing the client packet
    MSG_WriteByte(&mut buf, svc_EOF as c_int)?;

    // write it to the demo file
    let mut len = LittleLong(cl.clc.serverMessageSequence.wrapping_sub(1));
    FS_Write(&len.to_ne_bytes(), cl.clc.demofile)?;

    len = LittleLong(buf.cursize);
    FS_Write(&len.to_ne_bytes(), cl.clc.demofile)?;
    FS_Write(buf.bytes(), cl.clc.demofile)?;

    // the rest of the demo file will be copied from net messages;
    Ok(())
}

/*
=======================================================================

CLIENT SIDE DEMO PLAYBACK

=======================================================================
*/

/*
=================
CL_DemoCompleted
=================
*/
fn demo_completed(g: &mut ClGuard) -> ComResult<()> {
    if cl_timedemo.try_get().is_some_and(|c| c.integer() != 0) {
        let time = platform().milliseconds().wrapping_sub(g.clc.timeDemoStart);
        if time > 0 {
            com_printf!(
                c"%i frames, %3.1f seconds: %3.1f fps\n".as_ptr(),
                g.clc.timeDemoFrames,
                time as f64 / 1000.0,
                g.clc.timeDemoFrames as f64 * 1000.0 / time as f64,
            );
        }
    }

    disconnect(g, true)?;
    next_demo(g)?;
    Ok(())
}

/*
=================
CL_ReadDemoMessage
=================
*/
pub fn CL_ReadDemoMessage(g: &mut ClGuard) -> ComResult<()> {
    let mut buf = msg_t::default();

    if g.clc.demofile == 0 {
        demo_completed(g)?;
        return Ok(());
    }

    // get the sequence number
    let mut word = [0u8; 4];
    let mut r = FS_Read(&mut word, g.clc.demofile)?;
    if r != 4 {
        demo_completed(g)?;
        return Ok(());
    }
    g.clc.serverMessageSequence = LittleLong(c_int::from_ne_bytes(word));

    // init the message
    MSG_Init(&mut buf, MAX_MSGLEN as c_int);

    // get the length
    r = FS_Read(&mut word, g.clc.demofile)?;
    if r != 4 {
        demo_completed(g)?;
        return Ok(());
    }
    buf.cursize = LittleLong(c_int::from_ne_bytes(word));
    if buf.cursize == -1 {
        demo_completed(g)?;
        return Ok(());
    }
    if buf.cursize > buf.maxsize {
        return com_err!(ERR_DROP as c_int, c"CL_ReadDemoMessage: demoMsglen > MAX_MSGLEN".as_ptr());
    }
    // a negative length: see the module doc
    if buf.cursize < 0 {
        com_printf!(c"Demo file was truncated.\n".as_ptr());
        demo_completed(g)?;
        return Ok(());
    }
    let n = buf.cursize as usize;
    r = FS_Read(&mut buf.data[..n], g.clc.demofile)?;
    if r != buf.cursize {
        com_printf!(c"Demo file was truncated.\n".as_ptr());
        demo_completed(g)?;
        return Ok(());
    }

    g.clc.lastPacketTime = g.cls.realtime;
    buf.readcount = 0;
    CL_ParseServerMessage(g, &mut buf)?;
    Ok(())
}

/// demo_protocols[i] (qcommon's zero-terminated list)
#[inline]
fn demo_protocol(i: usize) -> c_int {
    demo_protocols[i]
}

/*
====================
CL_WalkDemoExt
====================
*/
/// The demo file for `arg` under the first of the demo protocols that has
/// one (0 if none) and the name the last try used
fn walk_demo_ext(arg: &CStr) -> ComResult<(FileHandle, CString)> {
    let mut i = 0;
    let mut demofile: FileHandle = 0;
    let mut name = CString::default();
    while demo_protocol(i) != 0 {
        name = va!(c"demos/%s.dm_%d", arg, demo_protocol(i));
        demofile = FS_FOpenFileRead(&name, QTRUE)?.1;
        if demofile != 0 {
            com_printf!(c"Demo file: %s\n".as_ptr(), name.as_ptr());
            break;
        } else {
            com_printf!(c"Not found: %s\n".as_ptr(), name.as_ptr());
        }
        i += 1;
    }
    Ok((demofile, name))
}

/*
====================
CL_PlayDemo_f

demo <demoname>

====================
*/
pub fn CL_PlayDemo_f() -> ComResult<()> {
    let mut g = enter();

    if Cmd_Argc() != 2 {
        com_printf!(c"playdemo <demoname>\n".as_ptr());
        return Ok(());
    }

    // make sure a local server is killed
    Cvar_Set(c"sv_killserver", c"1")?;

    disconnect(&mut g, true)?;

    // open the demo file
    let arg = Cmd_Argv(1);

    // check for an extension .dm_?? (?? is protocol)
    let ab = arg.to_bytes();
    let n = ab.len();
    let (demofile, name);
    if n > 6
        && ab[n - 6] == b'.'
        && (ab[n - 5] == b'd' || ab[n - 5] == b'D')
        && (ab[n - 4] == b'm' || ab[n - 4] == b'M')
        && ab[n - 3] == b'_'
    {
        let protocol = c_atoi(&cs_of(&ab[n - 2..]));
        let mut i = 0;
        while demo_protocol(i) != 0 {
            if demo_protocol(i) == protocol {
                break;
            }
            i += 1;
        }
        if demo_protocol(i) != 0 {
            let nm = va!(c"demos/%s", &arg);
            demofile = FS_FOpenFileRead(&nm, QTRUE)?.1;
            name = nm;
        } else {
            com_printf!(c"Protocol %d not supported for demos\n".as_ptr(), protocol);
            let retry = cs_of(&ab[..n - 6]);
            (demofile, name) = walk_demo_ext(&retry)?;
        }
    } else {
        (demofile, name) = walk_demo_ext(&arg)?;
    }
    g.clc.demofile = demofile;

    if g.clc.demofile == 0 {
        return com_err!(ERR_DROP as c_int, c"couldn't open %s".as_ptr(), name.as_ptr());
    }
    Q_strncpyz(&mut g.clc.demoName, &Cmd_Argv(1));

    Con_Close(&mut g);

    g.cls.state = CA_CONNECTED;
    g.clc.demoplaying = qtrue;
    Q_strncpyz(&mut g.cls.servername, &Cmd_Argv(1));

    // read demo messages until connected
    while g.cls.state >= CA_CONNECTED && g.cls.state < CA_PRIMED {
        CL_ReadDemoMessage(&mut g)?;
    }
    // don't get the first snapshot this frame, to prevent the long
    // time from the gamestate load from messing causing a time skip
    g.clc.firstDemoFrameSkipped = qfalse;
    Ok(())
}

/*
====================
CL_StartDemoLoop

Closing the main menu will restart the demo loop
====================
*/
pub fn CL_StartDemoLoop(cl: &mut ClState) {
    // start the demo loop again
    Cbuf_AddText(c"d1\n");
    cl.cls.keyCatchers = 0;
}

/*
==================
CL_NextDemo

Called when a demo or cinematic finishes
If the "nextdemo" cvar is set, that command will be issued
==================
*/
pub fn CL_NextDemo(g: &mut ClGuard) -> ComResult<()> {
    next_demo(g)
}

fn next_demo(g: &mut ClGuard) -> ComResult<()> {
    let mut v = [0 as c_char; MAX_STRING_CHARS as usize];

    Q_strncpyz(&mut v, &Cvar_VariableString(c"nextdemo"));
    com_dprintf!(c"CL_NextDemo: %s\n".as_ptr(), v.as_ptr());
    if v[0] == 0 {
        return Ok(());
    }

    Cvar_Set(c"nextdemo", c"")?;
    Cbuf_AddText(cstr(&v));
    Cbuf_AddText(c"\n");
    g.released(Cbuf_Execute)?;
    Ok(())
}

//======================================================================

/*
=====================
CL_ShutdownAll
=====================
*/
pub fn CL_ShutdownAll() -> ComResult<()> {
    let mut g = enter();
    shutdown_all(&mut g)
}

fn shutdown_all(g: &mut ClGuard) -> ComResult<()> {
    // clear sounds
    S_DisableSounds()?;
    // shutdown CGame
    CL_ShutdownCGame(g)?;
    // shutdown UI
    CL_ShutdownUI(g)?;

    // shutdown the renderer
    if let Some(re) = g.re {
        re.Shutdown(qfalse); // don't destroy window or context
    }

    g.cls.uiStarted = qfalse;
    g.cls.cgameStarted = qfalse;
    g.cls.rendererStarted = qfalse;
    g.cls.soundRegistered = qfalse;
    Ok(())
}

/*
=================
CL_FlushMemory

Called by CL_MapLoading, CL_Connect_f, CL_PlayDemo_f, and CL_ParseGamestate the only
ways a client gets into a game
Also called by Com_Error
=================
*/
pub fn CL_FlushMemory() -> ComResult<()> {
    let mut g = enter();
    flush_memory(&mut g)
}

pub fn flush_memory(g: &mut ClGuard) -> ComResult<()> {
    // shutdown all the client stuff
    shutdown_all(g)?;

    // if not running a server clear the collision map data
    if com_sv_running.get().integer() == 0 {
        CM_ClearMap();
    }

    start_hunk_users(g)?;
    Ok(())
}

/*
=====================
CL_MapLoading

A local server is starting to load a map, so update the
screen to let the user know about it, then dump all client
memory from cgame, ui, and renderer
=====================
*/
pub fn CL_MapLoading() -> ComResult<()> {
    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }
    let mut g = enter();

    Con_Close(&mut g);
    g.cls.keyCatchers = 0;

    // if we are already connected to the local host, stay connected
    if g.cls.state >= CA_CONNECTED && Q_stricmp(cstr(&g.cls.servername), c"localhost") == 0 {
        g.cls.state = CA_CONNECTED; // so the connect screen is drawn
        g.cls.updateInfoString.fill(0);
        g.clc.serverMessage.fill(0);
        g.cl.gameState = gameState_t::default();
        g.clc.lastPacketSentTime = -9999;
        SCR_UpdateScreen(&mut g)?;
    } else {
        // clear nextmap so the cinematic shutdown doesn't execute it
        Cvar_Set(c"nextmap", c"")?;
        disconnect(&mut g, true)?;
        Q_strncpyz(&mut g.cls.servername, c"localhost");
        g.cls.state = CA_CHALLENGING; // so the connect screen is drawn
        g.cls.keyCatchers = 0;
        SCR_UpdateScreen(&mut g)?;
        g.clc.connectTime = -RETRANSMIT_TIMEOUT;
        let name = g.cls.servername;
        string_to_adr(cstr(&name), &mut g.clc.serverAddress);
        // we don't need a challenge on the localhost

        check_for_resend(&mut g)?;
    }
    Ok(())
}

/*
=====================
CL_ClearState

Called before parsing a gamestate
=====================
*/
pub fn CL_ClearState(cl: &mut ClState) {
    //	S_StopAllSounds();

    cl.cl = clientActive_t::default();
}

/*
=====================
CL_Disconnect

Called when a connection, demo, or cinematic is being terminated.
Goes from a connected state to either a menu state or a console state
Sends a disconnect message to the server
This is also called on Com_Error and Com_Quit, so it shouldn't cause any errors
=====================
*/
pub fn CL_Disconnect(showMainMenu: bool) -> ComResult<()> {
    if com_cl_running.try_get().is_none() || com_cl_running.get().integer() == 0 {
        return Ok(());
    }
    let mut g = enter();
    disconnect(&mut g, showMainMenu)
}

pub fn disconnect(g: &mut ClGuard, showMainMenu: bool) -> ComResult<()> {
    if com_cl_running.try_get().is_none() || com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    // shutting down the client so enter full screen ui mode
    Cvar_Set(c"r_uiFullScreen", c"1")?;

    if g.clc.demorecording != 0 {
        stop_record(g)?;
    }

    if g.clc.download != 0 {
        FS_FCloseFile(g.clc.download)?;
        g.clc.download = 0;
    }
    g.clc.downloadName[0] = 0;
    g.clc.downloadTempName[0] = 0;
    Cvar_Set(c"cl_downloadName", c"")?;

    if g.clc.demofile != 0 {
        FS_FCloseFile(g.clc.demofile)?;
        g.clc.demofile = 0;
    }

    if crate::types::uivm().is_some() && showMainMenu {
        crate::cl_ui::ui_set_active_menu(g, UIMENU_NONE)?;
    }

    SCR_StopCinematic(g)?;
    S_ClearSoundBuffer();

    // send a disconnect message to the server
    // send it a few times in case one is dropped
    if g.cls.state >= CA_CONNECTED {
        CL_AddReliableCommand(g, c"disconnect")?;
        CL_WritePacket(g)?;
        CL_WritePacket(g)?;
        CL_WritePacket(g)?;
    }

    CL_ClearState(g);

    // wipe the client connection
    g.clc = clientConnection_t::default();

    g.cls.state = CA_DISCONNECTED;

    // allow cheats locally
    Cvar_Set(c"sv_cheats", c"1")?;

    // not connected to a pure server anymore
    g.cl_connectedToPureServer = 0;
    Ok(())
}

/*
===================
CL_ForwardCommandToServer

adds the current command line as a clientCommand
things like godmode, noclip, etc, are commands directed to the server,
so when they are typed in at the console, they will need to be forwarded.
===================
*/
pub fn CL_ForwardCommandToServer(string: &CStr) -> ComResult<()> {
    let mut g = enter();
    let cmd = Cmd_Argv(0);

    // ignore key up commands
    if cmd.to_bytes().first() == Some(&b'-') {
        return Ok(());
    }

    if g.clc.demoplaying != 0 || g.cls.state < CA_CONNECTED || cmd.to_bytes().first() == Some(&b'+') {
        com_printf!(c"Unknown command \"%s\"\n".as_ptr(), cmd.as_ptr());
        return Ok(());
    }

    if Cmd_Argc() > 1 {
        CL_AddReliableCommand(&mut g, string)?;
    } else {
        CL_AddReliableCommand(&mut g, &cmd)?;
    }
    Ok(())
}

/*
===================
CL_RequestMotd

===================
*/
fn request_motd(cl: &mut ClState) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    if cl_motd.get().integer() == 0 {
        return;
    }
    com_printf!(c"Resolving %s\n".as_ptr(), c"update.quake3arena.com".as_ptr());
    if !string_to_adr(c"update.quake3arena.com", &mut cl.cls.updateServer) {
        com_printf!(c"Couldn't resolve address\n".as_ptr());
        return;
    }
    cl.cls.updateServer.port = BigShort(PORT_UPDATE as i16) as u16;
    com_printf!(
        c"%s resolved to %i.%i.%i.%i:%i\n".as_ptr(),
        c"update.quake3arena.com".as_ptr(),
        cl.cls.updateServer.ip[0] as c_int,
        cl.cls.updateServer.ip[1] as c_int,
        cl.cls.updateServer.ip[2] as c_int,
        cl.cls.updateServer.ip[3] as c_int,
        BigShort(cl.cls.updateServer.port as i16) as c_int,
    );

    info[0] = 0;
    // NOTE TTimo xoring against Com_Milliseconds, otherwise we may not have a true randomization
    // only srand I could catch before here is tr_noise.c l:26 srand(1001)
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=382
    // NOTE: the Com_Milliseconds xoring only affects the lower 16-bit word,
    //   but I decided it was enough randomization
    let r1 = c_rand();
    let r2 = c_rand();
    let ms = Com_Milliseconds();
    com_sprintf!(&mut cl.cls.updateChallenge, c"%i", (r1.wrapping_shl(16) ^ r2) ^ ms);

    Info_SetValueForKey(&mut info, c"challenge", cstr(&cl.cls.updateChallenge));
    Info_SetValueForKey(&mut info, c"renderer", cstr(&cl.cls.glconfig.renderer_string));
    Info_SetValueForKey(&mut info, c"version", &com_version.get().string());

    net_out_of_band_print!(NS_CLIENT, cl.cls.updateServer, c"getmotd \"%s\"\n".as_ptr(), info.as_ptr());
}

/*
===================
CL_RequestAuthorization

Authorization server protocol
-----------------------------

All commands are text in Q3 out of band packets (leading 0xff 0xff 0xff 0xff).

Whenever the client tries to get a challenge from the server it wants to
connect to, it also blindly fires off a packet to the authorize server:

getKeyAuthorize <challenge> <cdkey>

cdkey may be "demo"


#OLD The authorize server returns a:
#OLD
#OLD keyAthorize <challenge> <accept | deny>
#OLD
#OLD A client will be accepted if the cdkey is valid and it has not been used by any other IP
#OLD address in the last 15 minutes.


The server sends a:

getIpAuthorize <challenge> <ip>

The authorize server returns a:

ipAuthorize <challenge> <accept | deny | demo | unknown >

A client will be accepted if a valid cdkey was sent by that ip (only) in the last 15 minutes.
If no response is received from the authorize server after two tries, the client will be let
in anyway.
===================
*/
fn request_authorization(cl: &mut ClState) -> ComResult<()> {
    let mut nums = [0 as c_char; 64];

    if cl.cls.authorizeServer.port == 0 {
        com_printf!(c"Resolving %s\n".as_ptr(), c"authorize.quake3arena.com".as_ptr());
        if !string_to_adr(c"authorize.quake3arena.com", &mut cl.cls.authorizeServer) {
            com_printf!(c"Couldn't resolve address\n".as_ptr());
            return Ok(());
        }

        cl.cls.authorizeServer.port = BigShort(PORT_AUTHORIZE as i16) as u16;
        com_printf!(
            c"%s resolved to %i.%i.%i.%i:%i\n".as_ptr(),
            c"authorize.quake3arena.com".as_ptr(),
            cl.cls.authorizeServer.ip[0] as c_int,
            cl.cls.authorizeServer.ip[1] as c_int,
            cl.cls.authorizeServer.ip[2] as c_int,
            cl.cls.authorizeServer.ip[3] as c_int,
            BigShort(cl.cls.authorizeServer.port as i16) as c_int,
        );
    }
    if cl.cls.authorizeServer.type_ == NA_BAD {
        return Ok(());
    }

    if Cvar_VariableValue(c"fs_restrict") != 0.0 {
        Q_strncpyz(&mut nums, c"demota");
    } else {
        // only grab the alphanumeric values from the cdkey, to avoid any dashes or spaces
        let key = cl_cdkey();
        let mut j = 0;
        let mut l = len_of(&key);
        if l > 32 {
            l = 32;
        }
        for &ch in &key[..l] {
            if (ch >= b'0' as c_char && ch <= b'9' as c_char)
                || (ch >= b'a' as c_char && ch <= b'z' as c_char)
                || (ch >= b'A' as c_char && ch <= b'Z' as c_char)
            {
                nums[j] = ch;
                j += 1;
            }
        }
        nums[j] = 0;
    }

    let fs = Cvar_Get(c"cl_anonymous", c"0", CVAR_INIT | CVAR_SYSTEMINFO)?;

    net_out_of_band_print!(
        NS_CLIENT,
        cl.cls.authorizeServer,
        c"getKeyAuthorize %i %s".as_ptr(),
        fs.integer(),
        nums.as_ptr(),
    );
    Ok(())
}

/*
======================================================================

CONSOLE COMMANDS

======================================================================
*/

/*
==================
CL_ForwardToServer_f
==================
*/
pub fn CL_ForwardToServer_f() -> ComResult<()> {
    let mut g = enter();
    if g.cls.state != CA_ACTIVE || g.clc.demoplaying != 0 {
        com_printf!(c"Not connected to a server.\n".as_ptr());
        return Ok(());
    }

    // don't forward the first argument
    if Cmd_Argc() > 1 {
        CL_AddReliableCommand(&mut g, &Cmd_Args())?;
    }
    Ok(())
}

/*
==================
CL_Setenv_f

Mostly for controlling voodoo environment variables
==================
*/
pub fn CL_Setenv_f() -> ComResult<()> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let argc = Cmd_Argc();

    if argc > 2 {
        let mut buffer: Vec<u8> = Vec::new();

        cat_bounded(&mut buffer, Cmd_Argv(1).to_bytes(), 1024);
        cat_bounded(&mut buffer, b"=", 1024);

        for i in 2..argc {
            cat_bounded(&mut buffer, Cmd_Argv(i).to_bytes(), 1024);
            cat_bounded(&mut buffer, b" ", 1024);
        }

        // putenv(buffer): the name is up to the first '=', which is there
        // unless the name was cut off the buffer (see the module doc)
        if let Some(eq) = buffer.iter().position(|&b| b == b'=') {
            if eq > 0 {
                std::env::set_var(std::ffi::OsStr::from_bytes(&buffer[..eq]), std::ffi::OsStr::from_bytes(&buffer[eq + 1..]));
            }
        }
    } else if argc == 2 {
        let name = Cmd_Argv(1);
        let env = if name.to_bytes().is_empty() || name.to_bytes().contains(&b'=') {
            None
        } else {
            std::env::var_os(std::ffi::OsStr::from_bytes(name.to_bytes()))
        };

        if let Some(env) = env {
            let value = cs_of(&env.into_vec());
            com_printf!(c"%s=%s\n".as_ptr(), name.as_ptr(), value.as_ptr());
        } else {
            com_printf!(c"%s undefined\n".as_ptr(), name.as_ptr());
        }
    }
    Ok(())
}

/*
==================
CL_Disconnect_f
==================
*/
pub fn CL_Disconnect_f() -> ComResult<()> {
    let mut g = enter();
    disconnect_f(&mut g)
}

pub fn disconnect_f(g: &mut ClGuard) -> ComResult<()> {
    SCR_StopCinematic(g)?;
    Cvar_Set(c"ui_singlePlayerActive", c"0")?;
    if g.cls.state != CA_DISCONNECTED && g.cls.state != CA_CINEMATIC {
        return com_err!(ERR_DISCONNECT as c_int, c"Disconnected from server".as_ptr());
    }
    Ok(())
}

/*
================
CL_Reconnect_f

================
*/
pub fn CL_Reconnect_f() -> ComResult<()> {
    let g = enter();
    let servername = cstr(&g.cls.servername);
    if servername.to_bytes().is_empty() || servername == c"localhost" {
        com_printf!(c"Can't reconnect to localhost.\n".as_ptr());
        return Ok(());
    }
    Cvar_Set(c"ui_singlePlayerActive", c"0")?;
    Cbuf_AddText(&va!(c"connect %s\n", servername));
    Ok(())
}

/*
================
CL_Connect_f

================
*/
pub fn CL_Connect_f() -> ComResult<()> {
    let mut g = enter();
    if Cmd_Argc() != 2 {
        com_printf!(c"usage: connect [server]\n".as_ptr());
        return Ok(());
    }

    Cvar_Set(c"ui_singlePlayerActive", c"0")?;

    // fire a message off to the motd server
    request_motd(&mut g);

    // clear any previous "server full" type messages
    g.clc.serverMessage[0] = 0;

    let server_name = Cmd_Argv(1);

    if com_sv_running.get().integer() != 0 && server_name.as_c_str() == c"localhost" {
        // if running a local server, kill it
        g.released(|| server().shutdown(Some(c"Server quit\n")))?;
    }

    // make sure a local server is killed
    Cvar_Set(c"sv_killserver", c"1")?;
    g.released(|| server().frame(0))?;

    disconnect(&mut g, true)?;
    Con_Close(&mut g);

    /* MrE: 2000-09-13: now called in CL_DownloadsComplete
    CL_FlushMemory( );
    */

    Q_strncpyz(&mut g.cls.servername, &server_name);

    let name = g.cls.servername;
    if !string_to_adr(cstr(&name), &mut g.clc.serverAddress) {
        com_printf!(c"Bad server address\n".as_ptr());
        g.cls.state = CA_DISCONNECTED;
        return Ok(());
    }
    if g.clc.serverAddress.port == 0 {
        g.clc.serverAddress.port = BigShort(PORT_SERVER as i16) as u16;
    }
    com_printf!(
        c"%s resolved to %i.%i.%i.%i:%i\n".as_ptr(),
        g.cls.servername.as_ptr(),
        g.clc.serverAddress.ip[0] as c_int,
        g.clc.serverAddress.ip[1] as c_int,
        g.clc.serverAddress.ip[2] as c_int,
        g.clc.serverAddress.ip[3] as c_int,
        BigShort(g.clc.serverAddress.port as i16) as c_int,
    );

    // if we aren't playing on a lan, we need to authenticate
    // with the cd key
    if NET_IsLocalAddress(g.clc.serverAddress) != 0 {
        g.cls.state = CA_CHALLENGING;
    } else {
        g.cls.state = CA_CONNECTING;
    }

    g.cls.keyCatchers = 0;
    g.clc.connectTime = -99999; // CL_CheckForResend() will fire immediately
    g.clc.connectPacketCount = 0;

    // server connection string
    Cvar_Set(c"cl_currentServerAddress", &server_name)?;
    Ok(())
}

/*
=====================
CL_Rcon_f

  Send the rest of the command line over as
  an unconnected command.
=====================
*/
pub fn CL_Rcon_f() -> ComResult<()> {
    let g = enter();
    // uninitialised in the C when rconAddress doesn't resolve
    let mut to = netadr_t::default();

    let mut message: Vec<u8> = vec![0xff; 4];

    cat_bounded(&mut message, b"rcon ", 1024);

    cat_bounded(&mut message, rcon_client_password.get().string().to_bytes(), 1024);
    cat_bounded(&mut message, b" ", 1024);

    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=543
    cat_bounded(&mut message, Cmd_Cmd().to_bytes().get(5..).unwrap_or(&[]), 1024);

    if g.cls.state >= CA_CONNECTED {
        to = g.clc.netchan.remoteAddress;
    } else {
        if rconAddress.get().string_eq(c"") {
            com_printf!(c"You must either be connected,\nor set the 'rconAddress' cvar\nto issue rcon commands\n".as_ptr());

            return Ok(());
        }
        string_to_adr(&rconAddress.get().string(), &mut to);
        if to.port == 0 {
            to.port = BigShort(PORT_SERVER as i16) as u16;
        }
    }

    message.push(0);
    NET_SendPacket(NS_CLIENT, &message, to);
    Ok(())
}

/*
=================
CL_SendPureChecksums
=================
*/
fn send_pure_checksums(cl: &mut ClState) -> ComResult<()> {
    let mut cMsg = [0 as c_char; MAX_INFO_VALUE as usize];

    // if we are pure we need to send back a command with our referenced pk3 checksums
    let pChecksums = FS_ReferencedPakPureChecksums();

    // "cp"
    // "Yf"
    com_sprintf!(&mut cMsg, c"Yf ");
    Q_strcat(&mut cMsg, &va!(c"%d ", cl.cl.serverId));
    Q_strcat(&mut cMsg, &pChecksums);
    for c in cMsg.iter_mut().take(2) {
        *c = c.wrapping_add(10);
    }
    CL_AddReliableCommand(cl, cstr(&cMsg))?;
    Ok(())
}

/*
=================
CL_ResetPureClientAtServer
=================
*/
pub fn CL_ResetPureClientAtServer(cl: &mut ClState) -> ComResult<()> {
    CL_AddReliableCommand(cl, c"vdr")?;
    Ok(())
}

/*
=================
CL_Vid_Restart_f

Restart the video subsystem

we also have to reload the UI and CGame because the renderer
doesn't know what graphics to reload
=================
*/
pub fn CL_Vid_Restart_f() -> ComResult<()> {
    let mut g = enter();
    vid_restart(&mut g)
}

fn vid_restart(g: &mut ClGuard) -> ComResult<()> {
    // don't let them loop during the restart
    S_StopAllSounds()?;
    // shutdown the UI
    CL_ShutdownUI(g)?;
    // shutdown the CGame
    CL_ShutdownCGame(g)?;
    // shutdown the renderer and clear the renderer interface
    CL_ShutdownRef(g);
    // client is no longer pure untill new checksums are sent
    CL_ResetPureClientAtServer(g)?;
    // clear pak references
    FS_ClearPakReferences(FS_UI_REF | FS_CGAME_REF);
    // reinitialize the filesystem if the game directory or checksum has changed
    let feed = g.clc.checksumFeed;
    g.released(|| FS_ConditionalRestart(feed))?;

    g.cls.rendererStarted = qfalse;
    g.cls.uiStarted = qfalse;
    g.cls.cgameStarted = qfalse;
    g.cls.soundRegistered = qfalse;

    // unpause so the cgame definately gets a snapshot and renders a frame
    Cvar_Set(c"cl_paused", c"0")?;

    // initialize the renderer interface
    CL_InitRef(g)?;

    // startup all the client stuff
    start_hunk_users(g)?;

    // start the cgame if connected
    if g.cls.state > CA_CONNECTED && g.cls.state != CA_CINEMATIC {
        g.cls.cgameStarted = qtrue;
        CL_InitCGame(g)?;
        // send pure checksums
        send_pure_checksums(g)?;
    }
    Ok(())
}

/*
=================
CL_Snd_Restart_f

Restart the sound subsystem
The cgame and game must also be forced to restart because
handles will be invalid
=================
*/
pub fn CL_Snd_Restart_f() -> ComResult<()> {
    let mut g = enter();
    S_Shutdown();
    S_Init()?;

    vid_restart(&mut g)?;
    Ok(())
}

/*
==================
CL_PK3List_f
==================
*/
pub fn CL_OpenedPK3List_f() -> ComResult<()> {
    com_printf!(c"Opened PK3 Names: %s\n".as_ptr(), FS_LoadedPakNames().as_ptr());
    Ok(())
}

/*
==================
CL_PureList_f
==================
*/
pub fn CL_ReferencedPK3List_f() -> ComResult<()> {
    com_printf!(c"Referenced PK3 Names: %s\n".as_ptr(), FS_ReferencedPakNames().as_ptr());
    Ok(())
}

/*
==================
CL_Configstrings_f
==================
*/
pub fn CL_Configstrings_f() -> ComResult<()> {
    let g = enter();
    if g.cls.state != CA_ACTIVE {
        com_printf!(c"Not connected to a server.\n".as_ptr());
        return Ok(());
    }

    for i in 0..MAX_CONFIGSTRINGS {
        let ofs = g.cl.gameState.stringOffsets[i as usize];
        if ofs == 0 {
            continue;
        }
        com_printf!(c"%4i: %s\n".as_ptr(), i, config_string(&g.cl.gameState, i as usize).as_ptr());
    }
    Ok(())
}

/*
==============
CL_Clientinfo_f
==============
*/
pub fn CL_Clientinfo_f() -> ComResult<()> {
    let g = enter();
    com_printf!(c"--------- Client Information ---------\n".as_ptr());
    com_printf!(c"state: %i\n".as_ptr(), g.cls.state as c_int);
    com_printf!(c"Server: %s\n".as_ptr(), g.cls.servername.as_ptr());
    com_printf!(c"User info settings:\n".as_ptr());
    Info_Print(&Cvar_InfoString(CVAR_USERINFO));
    com_printf!(c"--------------------------------------\n".as_ptr());
    Ok(())
}

//====================================================================

/*
=================
CL_DownloadsComplete

Called when all downloading has been completed
=================
*/
pub fn CL_DownloadsComplete(g: &mut ClGuard) -> ComResult<()> {
    // if we downloaded files we need to restart the file system
    if g.clc.downloadRestart != 0 {
        g.clc.downloadRestart = qfalse;

        let feed = g.clc.checksumFeed;
        g.released(|| FS_Restart(feed))?; // We possibly downloaded a pak, restart the file system to load it

        // inform the server so we get new gamestate info
        CL_AddReliableCommand(g, c"donedl")?;

        // by sending the donedl command we request a new gamestate
        // so we don't want to load stuff yet
        return Ok(());
    }

    // let the client game init and load data
    g.cls.state = CA_LOADING;

    // Pump the loop, this may change gamestate!
    g.released(Com_EventLoop)?;

    // if the gamestate was changed by calling Com_EventLoop
    // then we loaded everything already and we don't want to do it again.
    if g.cls.state != CA_LOADING {
        return Ok(());
    }

    // starting to load a map so we get out of full screen ui mode
    Cvar_Set(c"r_uiFullScreen", c"0")?;

    // flush client memory and start loading stuff
    // this will also (re)load the UI
    // if this is a local client then only the client part of the hunk
    // will be cleared, note that this is done after the hunk mark has been set
    flush_memory(g)?;

    // initialize the CGame
    g.cls.cgameStarted = qtrue;
    CL_InitCGame(g)?;

    // set pure checksums
    send_pure_checksums(g)?;

    CL_WritePacket(g)?;
    CL_WritePacket(g)?;
    CL_WritePacket(g)?;
    Ok(())
}

/*
=================
CL_BeginDownload

Requests a file to download from the server.  Stores it in the current
game directory.
=================
*/
fn begin_download(cl: &mut ClState, localName: &CStr, remoteName: &CStr) -> ComResult<()> {
    com_dprintf!(
        c"***** CL_BeginDownload *****\nLocalname: %s\nRemotename: %s\n****************************\n".as_ptr(),
        localName.as_ptr(),
        remoteName.as_ptr(),
    );

    Q_strncpyz(&mut cl.clc.downloadName, localName);
    com_sprintf!(&mut cl.clc.downloadTempName, c"%s.tmp", localName);

    // Set so UI gets access to it
    Cvar_Set(c"cl_downloadName", remoteName)?;
    Cvar_Set(c"cl_downloadSize", c"0")?;
    Cvar_Set(c"cl_downloadCount", c"0")?;
    Cvar_SetValue(c"cl_downloadTime", cl.cls.realtime as f32)?;

    cl.clc.downloadBlock = 0; // Starting new file
    cl.clc.downloadCount = 0;

    CL_AddReliableCommand(cl, &va!(c"download %s", remoteName))?;
    Ok(())
}

/*
=================
CL_NextDownload

A download completed or failed
=================
*/
pub fn CL_NextDownload(g: &mut ClGuard) -> ComResult<()> {
    // We are looking to start a download here
    if g.clc.downloadList[0] != 0 {
        let list = cstr(&g.clc.downloadList).to_bytes().to_vec();
        let mut s = 0usize;

        // format is:
        //  @remotename@localname@remotename@localname, etc.

        if list[s] == b'@' {
            s += 1;
        }
        let remoteStart = s;

        let Some(at) = list[s..].iter().position(|&b| b == b'@') else {
            return CL_DownloadsComplete(g);
        };
        let remoteName = cs_of(&list[remoteStart..s + at]);
        s += at + 1;
        let localStart = s;
        let (localName, rest) = match list[s..].iter().position(|&b| b == b'@') {
            Some(at) => (cs_of(&list[localStart..s + at]), s + at + 1),
            None => (cs_of(&list[localStart..]), list.len()), // point at the nul byte
        };

        begin_download(g, &localName, &remoteName)?;

        g.clc.downloadRestart = qtrue;

        // move over the rest
        Q_strncpyz(&mut g.clc.downloadList, &cs_of(&list[rest..]));

        return Ok(());
    }

    CL_DownloadsComplete(g)?;
    Ok(())
}

/*
=================
CL_InitDownloads

After receiving a valid game state, we valid the cgame and local zip files here
and determine if we need to download them
=================
*/
pub fn CL_InitDownloads(g: &mut ClGuard) -> ComResult<()> {
    if cl_allowDownload.get().integer() == 0 {
        // autodownload is disabled on the client
        // but it's possible that some referenced files on the server are missing
        if let Some(missingfiles) = FS_ComparePaks(1024, false) {
            // NOTE TTimo I would rather have that printed as a modal message box
            //   but at this point while joining the game we don't know wether we will successfully join or not
            com_printf!(
                c"\nWARNING: You are missing some files referenced by the server:\n%sYou might not be able to join the game\nGo to the setting menu to turn on autodownload, or get the file elsewhere\n\n".as_ptr(),
                missingfiles.as_ptr(),
            );
        }
    } else if let Some(needed) = FS_ComparePaks(MAX_INFO_STRING as usize, true) {
        Q_strncpyz(&mut g.clc.downloadList, &needed);
        com_printf!(c"Need paks: %s\n".as_ptr(), g.clc.downloadList.as_ptr());

        if g.clc.downloadList[0] != 0 {
            // if autodownloading is not enabled on the server
            g.cls.state = CA_CONNECTED;
            CL_NextDownload(g)?;
            return Ok(());
        }
    }

    CL_DownloadsComplete(g)?;
    Ok(())
}

/*
=================
CL_CheckForResend

Resend a connect message if the last one has timed out
=================
*/
fn check_for_resend(cl: &mut ClState) -> ComResult<()> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut data = [0 as c_char; MAX_INFO_STRING as usize];

    // don't send anything if playing back a demo
    if cl.clc.demoplaying != 0 {
        return Ok(());
    }

    // resend if we haven't gotten a reply yet
    if cl.cls.state != CA_CONNECTING && cl.cls.state != CA_CHALLENGING {
        return Ok(());
    }

    if cl.cls.realtime.wrapping_sub(cl.clc.connectTime) < RETRANSMIT_TIMEOUT {
        return Ok(());
    }

    cl.clc.connectTime = cl.cls.realtime; // for retransmit requests
    cl.clc.connectPacketCount = cl.clc.connectPacketCount.wrapping_add(1);

    match cl.cls.state {
        CA_CONNECTING => {
            // requesting a challenge
            if !platform().is_lan_address(cl.clc.serverAddress) {
                request_authorization(cl)?;
            }
            net_out_of_band_print!(NS_CLIENT, cl.clc.serverAddress, c"getchallenge".as_ptr());
        }

        CA_CHALLENGING => {
            // sending back the challenge
            let port = c_ftoi(Cvar_VariableValue(c"net_qport"));

            Q_strncpyz(&mut info, &Cvar_InfoString(CVAR_USERINFO));
            Info_SetValueForKey(&mut info, c"protocol", &va!(c"%i", PROTOCOL_VERSION));
            Info_SetValueForKey(&mut info, c"qport", &va!(c"%i", port));
            Info_SetValueForKey(&mut info, c"challenge", &va!(c"%i", cl.clc.challenge));

            Q_strncpyz(&mut data, c"connect ");
            // TTimo adding " " around the userinfo string to avoid truncated userinfo on the server
            //   (Com_TokenizeString tokenizes around spaces)
            data[8] = b'"' as c_char;

            // the C writes past data for a longer userinfo (see the module doc)
            let mut n = len_of(&info);
            if n > MAX_INFO_STRING as usize - 11 {
                n = MAX_INFO_STRING as usize - 11;
            }
            let mut i = 0;
            while i < n {
                data[9 + i] = info[i]; // + (clc.challenge)&0x3;
                i += 1;
            }
            data[9 + i] = b'"' as c_char;
            data[10 + i] = 0;

            // NOTE TTimo don't forget to set the right data length!
            NET_OutOfBandData(NS_CLIENT, cl.clc.serverAddress, &bytes(&data)[..i + 10]);
            // the most current userinfo has been sent, so watch for any
            // newer changes to userinfo variables
            cvar_modifiedFlags.fetch_and(!CVAR_USERINFO, Relaxed);
        }

        _ => return com_err!(ERR_FATAL as c_int, c"CL_CheckForResend: bad cls.state".as_ptr()),
    }
    Ok(())
}

/*
===================
CL_DisconnectPacket

Sometimes the server can drop the client and the netchan based
disconnect can be lost.  If the client continues to send packets
to the server, the server will send out of band disconnect packets
to the client so it doesn't have to wait for the full timeout period.
===================
*/
fn disconnect_packet(g: &mut ClGuard, from: netadr_t) -> ComResult<()> {
    if g.cls.state < CA_AUTHORIZING {
        return Ok(());
    }

    // if not from our server, ignore it
    if NET_CompareAdr(from, g.clc.netchan.remoteAddress) == 0 {
        return Ok(());
    }

    // if we have received packets within three seconds, ignore it
    // (it might be a malicious spoof)
    if g.cls.realtime.wrapping_sub(g.clc.lastPacketTime) < 3000 {
        return Ok(());
    }

    // drop the connection
    com_printf!(c"Server disconnected for unknown reason\n".as_ptr());
    Cvar_Set(c"com_errorMessage", c"Server disconnected for unknown reason\n")?;
    disconnect(g, true)?;
    Ok(())
}

/*
===================
CL_MotdPacket

===================
*/
fn motd_packet(cl: &mut ClState, from: netadr_t) -> ComResult<()> {
    // if not from our server, ignore it
    if NET_CompareAdr(from, cl.cls.updateServer) == 0 {
        return Ok(());
    }

    let info = Cmd_Argv(1);

    // check challenge
    let challenge = Info_ValueForKey(&info, c"challenge");
    if challenge.as_c_str() != cstr(&cl.cls.updateChallenge) {
        return Ok(());
    }

    let challenge = Info_ValueForKey(&info, c"motd");

    Q_strncpyz(&mut cl.cls.updateInfoString, &info);
    Cvar_Set(c"cl_motdString", &challenge)?;
    Ok(())
}

/*
===================
CL_InitServerInfo
===================
*/
pub fn CL_InitServerInfo(server: &mut serverInfo_t, address: &serverAddress_t) {
    server.adr.type_ = NA_IP;
    server.adr.ip[0] = address.ip[0];
    server.adr.ip[1] = address.ip[1];
    server.adr.ip[2] = address.ip[2];
    server.adr.ip[3] = address.ip[3];
    server.adr.port = address.port;
    server.clients = 0;
    server.hostName[0] = 0;
    server.mapName[0] = 0;
    server.maxClients = 0;
    server.maxPing = 0;
    server.minPing = 0;
    server.ping = -1;
    server.game[0] = 0;
    server.gameType = 0;
    server.netType = 0;
}

const MAX_SERVERSPERPACKET: usize = 256;

/*
===================
CL_ServersResponsePacket
===================
*/
fn servers_response_packet(cl: &mut ClState, _from: netadr_t, msg: &mut msg_t) {
    let mut addresses = [serverAddress_t::default(); MAX_SERVERSPERPACKET];
    let total: c_int;

    com_printf!(c"CL_ServersResponsePacket\n".as_ptr());

    if cl.cls.numglobalservers == -1 {
        // state to detect lack of servers or lack of response
        cl.cls.numglobalservers = 0;
        cl.cls.numGlobalServerAddresses = 0;
    }

    if cl.cls.nummplayerservers == -1 {
        cl.cls.nummplayerservers = 0;
    }

    // parse through server response string
    let mut numservers = 0usize;
    // buffptr and buffend as offsets into msg->data; a byte past the
    // buffer reads as 0 (see the module doc)
    let maxsize = msg.maxsize as isize;
    let byte_at = |k: isize| -> u8 {
        if k >= 0 && k < maxsize {
            msg.data.get(k as usize).copied().unwrap_or(0)
        } else {
            0
        }
    };
    let mut buffptr: isize = 0;
    let buffend: isize = msg.cursize as isize;
    while buffptr + 1 < buffend {
        // advance to initial token
        loop {
            let b = byte_at(buffptr);
            buffptr += 1;
            if b == b'\\' {
                break;
            }
            if buffptr >= buffend {
                break;
            }
        }

        if buffptr >= buffend - 6 {
            break;
        }

        // parse out ip
        let a = &mut addresses[numservers];
        a.ip[0] = byte_at(buffptr);
        buffptr += 1;
        a.ip[1] = byte_at(buffptr);
        buffptr += 1;
        a.ip[2] = byte_at(buffptr);
        buffptr += 1;
        a.ip[3] = byte_at(buffptr);
        buffptr += 1;

        // parse out port
        a.port = (byte_at(buffptr) as u16) << 8;
        buffptr += 1;
        a.port = a.port.wrapping_add(byte_at(buffptr) as u16);
        buffptr += 1;
        a.port = BigShort(a.port as i16) as u16;

        // syntax check
        if byte_at(buffptr) != b'\\' {
            break;
        }

        com_dprintf!(
            c"server: %d ip: %d.%d.%d.%d:%d\n".as_ptr(),
            numservers as c_int,
            a.ip[0] as c_int,
            a.ip[1] as c_int,
            a.ip[2] as c_int,
            a.ip[3] as c_int,
            a.port as c_int,
        );

        numservers += 1;
        if numservers >= MAX_SERVERSPERPACKET {
            break;
        }

        // parse out EOT
        if byte_at(buffptr + 1) == b'E' && byte_at(buffptr + 2) == b'O' && byte_at(buffptr + 3) == b'T' {
            break;
        }
    }

    let mut count: c_int;
    let max: c_int;
    if cl.cls.masterNum == 0 {
        count = cl.cls.numglobalservers;
        max = MAX_GLOBAL_SERVERS;
    } else {
        count = cl.cls.nummplayerservers;
        max = MAX_OTHER_SERVERS;
    }

    let mut i = 0usize;
    while i < numservers && count < max {
        // a negative count indexes before the array (see the module doc)
        if count < 0 {
            break;
        }
        // build net address
        let server = if cl.cls.masterNum == 0 {
            &mut cl.cls.globalServers[count as usize]
        } else {
            &mut cl.cls.mplayerServers[count as usize]
        };

        CL_InitServerInfo(server, &addresses[i]);
        // advance to next slot
        count += 1;
        i += 1;
    }

    // if getting the global list
    if cl.cls.masterNum == 0 && cl.cls.numGlobalServerAddresses < MAX_GLOBAL_SERVERS {
        // if we couldn't store the servers in the main list anymore
        while i < numservers && count >= max {
            // the C checks the bound only before the loop (see the module doc)
            if !(0..MAX_GLOBAL_SERVERS).contains(&cl.cls.numGlobalServerAddresses) {
                break;
            }
            // just store the addresses in an additional list
            let addr = &mut cl.cls.globalServerAddresses[cl.cls.numGlobalServerAddresses as usize];
            cl.cls.numGlobalServerAddresses += 1;
            addr.ip[0] = addresses[i].ip[0];
            addr.ip[1] = addresses[i].ip[1];
            addr.ip[2] = addresses[i].ip[2];
            addr.ip[3] = addresses[i].ip[3];
            addr.port = addresses[i].port;
            i += 1;
        }
    }

    if cl.cls.masterNum == 0 {
        cl.cls.numglobalservers = count;
        total = count.wrapping_add(cl.cls.numGlobalServerAddresses);
    } else {
        cl.cls.nummplayerservers = count;
        total = count;
    }

    com_printf!(c"%d servers parsed (total %d)\n".as_ptr(), numservers as c_int, total);
}

/*
=================
CL_ConnectionlessPacket

Responses to broadcasts, etc
=================
*/
fn connectionless_packet(g: &mut ClGuard, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg)?; // skip the -1

    let s = MSG_ReadStringLine(msg)?;

    Cmd_TokenizeString(&s);

    let c = Cmd_Argv(0);

    com_dprintf!(c"CL packet %s: %s\n".as_ptr(), NET_AdrToString(from).as_ptr(), c.as_ptr());

    // challenge from the server we are connecting to
    if Q_stricmp(&c, c"challengeResponse") == 0 {
        if g.cls.state != CA_CONNECTING {
            com_printf!(c"Unwanted challenge response received.  Ignored.\n".as_ptr());
        } else {
            // start sending challenge repsonse instead of challenge request packets
            g.clc.challenge = c_atoi(&Cmd_Argv(1));
            g.cls.state = CA_CHALLENGING;
            g.clc.connectPacketCount = 0;
            g.clc.connectTime = -99999;

            // take this address as the new server address.  This allows
            // a server proxy to hand off connections to multiple servers
            g.clc.serverAddress = from;
            com_dprintf!(c"challengeResponse: %d\n".as_ptr(), g.clc.challenge);
        }
        return Ok(());
    }

    // server connection
    if Q_stricmp(&c, c"connectResponse") == 0 {
        if g.cls.state >= CA_CONNECTED {
            com_printf!(c"Dup connect received.  Ignored.\n".as_ptr());
            return Ok(());
        }
        if g.cls.state != CA_CHALLENGING {
            com_printf!(c"connectResponse packet while not connecting.  Ignored.\n".as_ptr());
            return Ok(());
        }
        if NET_CompareBaseAdr(from, g.clc.serverAddress) == 0 {
            com_printf!(c"connectResponse from a different address.  Ignored.\n".as_ptr());
            // the C's one static buffer holds the sender's address for both
            // (see the module doc)
            let got = NET_AdrToString(from);
            com_printf!(c"%s should have been %s\n".as_ptr(), got.as_ptr(), got.as_ptr());
            return Ok(());
        }
        Netchan_Setup(NS_CLIENT, &mut g.clc.netchan, from, c_ftoi(Cvar_VariableValue(c"net_qport")));
        g.cls.state = CA_CONNECTED;
        g.clc.lastPacketSentTime = -9999; // send first packet immediately
        return Ok(());
    }

    // server responding to an info broadcast
    if Q_stricmp(&c, c"infoResponse") == 0 {
        server_info_packet(g, from, msg)?;
        return Ok(());
    }

    // server responding to a get playerlist
    if Q_stricmp(&c, c"statusResponse") == 0 {
        server_status_response(g, from, msg)?;
        return Ok(());
    }

    // a disconnect message from the server, which will happen if the server
    // dropped the connection but it is still getting packets from us
    if Q_stricmp(&c, c"disconnect") == 0 {
        disconnect_packet(g, from)?;
        return Ok(());
    }

    // echo request from server
    if Q_stricmp(&c, c"echo") == 0 {
        net_out_of_band_print!(NS_CLIENT, from, c"%s".as_ptr(), Cmd_Argv(1).as_ptr());
        return Ok(());
    }

    // cd check
    if Q_stricmp(&c, c"keyAuthorize") == 0 {
        // we don't use these now, so dump them on the floor
        return Ok(());
    }

    // global MOTD from id
    if Q_stricmp(&c, c"motd") == 0 {
        motd_packet(g, from)?;
        return Ok(());
    }

    // echo request from server
    if Q_stricmp(&c, c"print") == 0 {
        let s = MSG_ReadString(msg)?;
        Q_strncpyz(&mut g.clc.serverMessage, &s);
        com_printf!(c"%s".as_ptr(), s.as_ptr());
        return Ok(());
    }

    // echo request from server
    if Q_strncmp(&c, c"getserversResponse", 18) == 0 {
        servers_response_packet(g, from, msg);
        return Ok(());
    }

    com_dprintf!(c"Unknown connectionless packet command.\n".as_ptr());
    Ok(())
}

/*
=================
CL_PacketEvent

A packet has arrived from the main event loop
=================
*/
pub fn CL_PacketEvent(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    let mut g = enter();
    g.clc.lastPacketTime = g.cls.realtime;

    let first = msg.data.first_chunk::<4>().map(|w| c_int::from_ne_bytes(*w));
    if msg.cursize >= 4 && first == Some(-1) {
        connectionless_packet(&mut g, from, msg)?;
        return Ok(());
    }

    if g.cls.state < CA_CONNECTED {
        return Ok(()); // can't be a valid sequenced packet
    }

    if msg.cursize < 4 {
        com_printf!(c"%s: Runt packet\n".as_ptr(), NET_AdrToString(from).as_ptr());
        return Ok(());
    }

    //
    // packet from server
    //
    if NET_CompareAdr(from, g.clc.netchan.remoteAddress) == 0 {
        com_dprintf!(c"%s:sequenced packet without connection\n".as_ptr(), NET_AdrToString(from).as_ptr());
        // FIXME: send a client disconnect?
        return Ok(());
    }

    if CL_Netchan_Process(&mut g, msg)? == 0 {
        return Ok(()); // out of order, duplicated, etc
    }

    // the header is different lengths for reliable and unreliable messages
    let headerBytes = msg.readcount;

    // track the last message received so it can be returned in
    // client messages, allowing the server to detect a dropped
    // gamestate
    g.clc.serverMessageSequence = LittleLong(c_int::from_ne_bytes(*msg.data.first_chunk::<4>().unwrap_or(&[0; 4])));

    g.clc.lastPacketTime = g.cls.realtime;
    CL_ParseServerMessage(&mut g, msg)?;

    //
    // we don't know if it is ok to save a demo message until
    // after we have parsed the frame
    //
    if g.clc.demorecording != 0 && g.clc.demowaiting == 0 {
        CL_WriteDemoMessage(&mut g, msg, headerBytes)?;
    }
    Ok(())
}

/*
==================
CL_CheckTimeout

==================
*/
fn check_timeout(g: &mut ClGuard) -> ComResult<()> {
    //
    // check timeout
    //
    if (cl_paused.get().integer() == 0 || sv_paused.get().integer() == 0)
        && g.cls.state >= CA_CONNECTED
        && g.cls.state != CA_CINEMATIC
        && g.cls.realtime.wrapping_sub(g.clc.lastPacketTime) as f32 > cl_timeout.get().value() * 1000.0
    {
        g.cl.timeoutcount = g.cl.timeoutcount.wrapping_add(1);
        if g.cl.timeoutcount > 5 {
            // timeoutcount saves debugger
            com_printf!(c"\nServer connection timed out.\n".as_ptr());
            disconnect(g, true)?;
        }
    } else {
        g.cl.timeoutcount = 0;
    }
    Ok(())
}

//============================================================================

/*
==================
CL_CheckUserinfo

==================
*/
fn check_userinfo(cl: &mut ClState) -> ComResult<()> {
    // don't add reliable commands when not yet connected
    if cl.cls.state < CA_CHALLENGING {
        return Ok(());
    }
    // don't overflow the reliable command buffer when paused
    if cl_paused.get().integer() != 0 {
        return Ok(());
    }
    // send a reliable userinfo update if needed
    if cvar_modifiedFlags.load(Relaxed) & CVAR_USERINFO != 0 {
        cvar_modifiedFlags.fetch_and(!CVAR_USERINFO, Relaxed);
        CL_AddReliableCommand(cl, &va!(c"userinfo \"%s\"", &Cvar_InfoString(CVAR_USERINFO)))?;
    }
    Ok(())
}

/*
==================
CL_Frame

==================
*/
pub fn CL_Frame(msec: c_int) -> ComResult<()> {
    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }
    let mut g = enter();
    frame(&mut g, msec)
}

fn frame(g: &mut ClGuard, mut msec: c_int) -> ComResult<()> {
    if g.cls.state == CA_DISCONNECTED && (g.cls.keyCatchers & KEYCATCH_UI) == 0 && com_sv_running.get().integer() == 0 {
        // if disconnected, bring up the menu
        S_StopAllSounds()?;
        crate::cl_ui::ui_set_active_menu(g, UIMENU_MAIN)?;
    }

    // if recording an avi, lock to a fixed fps
    if cl_avidemo.get().integer() != 0 && msec != 0 {
        // save the current screen
        if g.cls.state == CA_ACTIVE || cl_forceavidemo.get().integer() != 0 {
            g.released(|| Cbuf_ExecuteText(EXEC_NOW as c_int, c"screenshot silent\n"))?;
        }
        // fixed time for next frame'
        msec = c_ftoi((1000 / cl_avidemo.get().integer()) as f32 * com_timescale.get().value());
        if msec == 0 {
            msec = 1;
        }
    }

    // save the msec before checking pause
    g.cls.realFrametime = msec;

    // decide the simulation time
    g.cls.frametime = msec;

    g.cls.realtime = g.cls.realtime.wrapping_add(g.cls.frametime);
    g.sync_mirror();

    if cl_timegraph.get().integer() != 0 {
        let value = (g.cls.realFrametime as f64 * 0.25) as f32;
        SCR_DebugGraph(g, value, 0);
    }

    // see if we need to update any userinfo
    check_userinfo(g)?;

    // if we haven't gotten a packet in a long time,
    // drop the connection
    check_timeout(g)?;

    // send intentions now
    CL_SendCmd(g)?;

    // resend a connection request if necessary
    check_for_resend(g)?;

    // decide on the serverTime to render
    CL_SetCGameTime(g)?;

    // update the screen
    SCR_UpdateScreen(g)?;

    // update audio
    S_Update()?;

    // advance local effects for next frame
    SCR_RunCinematic(g)?;

    Con_RunConsole(g);

    g.cls.framecount = g.cls.framecount.wrapping_add(1);
    Ok(())
}

//============================================================================

/*
================
CL_RefPrintf

DLL glue
================
*/
/// `void QDECL CL_RefPrintf( int print_level, const char *fmt, ...)` after
/// its vsnprintf into a MAXPRINTMSG buffer: the renderer's ri.Printf, which
/// formats into a buffer of that size at the call site (ri_printf!).
pub fn CL_RefPrint(print_level: c_int, msg: &CStr) {
    if print_level == PRINT_ALL as c_int {
        com_printf!(c"%s".as_ptr(), msg.as_ptr());
    } else if print_level == PRINT_WARNING as c_int {
        com_printf!(c"^3%s".as_ptr(), msg.as_ptr()); // yellow
    } else if print_level == PRINT_DEVELOPER as c_int {
        com_dprintf!(c"^1%s".as_ptr(), msg.as_ptr()); // red
    }
}

/*
============
CL_ShutdownRef
============
*/
pub fn CL_ShutdownRef(cl: &mut ClState) {
    if let Some(re) = cl.re.take() {
        re.Shutdown(qtrue);
    }
}

/*
============
CL_InitRenderer
============
*/
fn init_renderer(cl: &mut ClState) {
    let re = cl.re.expect("the renderer is up");
    // this sets up the renderer and calls R_Init
    re.BeginRegistration(&mut cl.cls.glconfig);

    // load character sets
    cl.cls.charSetShader = re.RegisterShader(c"gfx/2d/bigchars");
    cl.cls.whiteShader = re.RegisterShader(c"white");
    cl.cls.consoleShader = re.RegisterShader(c"console");
    let width = cl.cls.glconfig.vidWidth / SMALLCHAR_WIDTH - 2;
    CON.enter().g_console_field_width = width;
    KEYS.enter().g_consoleField.widthInChars = width;
}

/*
============================
CL_StartHunkUsers

After the server has cleared the hunk, these will need to be restarted
This is the only place that any of these functions are called from
============================
*/
pub fn CL_StartHunkUsers() -> ComResult<()> {
    if com_cl_running.try_get().is_none() || com_cl_running.get().integer() == 0 {
        return Ok(());
    }
    let mut g = enter();
    start_hunk_users(&mut g)
}

pub fn start_hunk_users(g: &mut ClGuard) -> ComResult<()> {
    if com_cl_running.try_get().is_none() {
        return Ok(());
    }

    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    if g.cls.rendererStarted == 0 {
        g.cls.rendererStarted = qtrue;
        init_renderer(g);
    }

    if g.cls.soundStarted == 0 {
        g.cls.soundStarted = qtrue;
        S_Init()?;
    }

    if g.cls.soundRegistered == 0 {
        g.cls.soundRegistered = qtrue;
        S_BeginRegistration()?;
    }

    if g.cls.uiStarted == 0 {
        g.cls.uiStarted = qtrue;
        CL_InitUI(g)?;
    }
    Ok(())
}

pub fn CL_ScaledMilliseconds() -> c_int {
    c_ftoi(platform().milliseconds() as f32 * com_timescale.get().value())
}

/// The engine functions the renderer calls (CL_InitRef's refimport_t)
struct ClientRefImport;

static CLIENT_REF_IMPORT: &dyn RefImport = &ClientRefImport;

impl RefImport for ClientRefImport {
    fn Printf(&self, printLevel: c_int, msg: &CStr) {
        CL_RefPrint(printLevel, msg)
    }
    /// ri.Error: Com_Error, the message formatted by the renderer into a
    /// MAXPRINTMSG buffer (ri_error!), as Com_Error's vsnprintf did
    fn Error(&self, errorLevel: c_int, msg: &CStr) {
        com_error!(errorLevel, c"%s".as_ptr(), msg.as_ptr())
    }
    fn Milliseconds(&self) -> c_int {
        CL_ScaledMilliseconds()
    }
    fn Cvar_Get(&self, name: &CStr, value: &CStr, flags: c_int) -> CvarRef {
        Cvar_Get(name, value, flags).or_raise()
    }
    fn Cvar_Set(&self, name: &CStr, value: Option<&CStr>) {
        Cvar_Set2(name, value, true).or_raise();
    }
    fn Cmd_AddCommand(&self, name: &CStr, cmd: fn()) {
        Cmd_AddCommandRaw(name, cmd)
    }
    fn Cmd_RemoveCommand(&self, name: &CStr) {
        Cmd_RemoveCommand(name)
    }
    fn Cmd_Argc(&self) -> c_int {
        Cmd_Argc()
    }
    fn Cmd_Argv(&self, i: c_int) -> CString {
        Cmd_Argv(i)
    }
    fn CM_DrawDebugSurface(&self, drawPoly: &mut dyn FnMut(c_int, &[vec3_t])) {
        qcommon::raising::cm_draw_debug_surface(drawPoly)
    }
    fn FS_ReadFile(&self, name: &CStr) -> Option<Vec<u8>> {
        qcommon::raising::fs_read_file(name)
    }
    fn FS_ListFiles(&self, name: &CStr, extension: &CStr) -> Vec<CString> {
        qcommon::raising::fs_list_files(name, extension)
    }
    fn FS_WriteFile(&self, qpath: &CStr, buffer: &[u8]) {
        qcommon::raising::fs_write_file(qpath, buffer)
    }
    fn FS_FileExists(&self, file: &CStr) -> qboolean {
        qcommon::files::FS_FileExists(file) as qboolean
    }
    fn CIN_UploadCinematic(&self, handle: c_int) -> Option<CinUpload> {
        crate::cl_cin::CIN_UploadCinematic(handle)
    }
    fn CIN_PlayCinematic(&self, arg0: &CStr, xpos: c_int, ypos: c_int, width: c_int, height: c_int, bits: c_int) -> c_int {
        crate::cl_cin::CIN_PlayCinematic_ri(arg0, xpos, ypos, width, height, bits)
    }
    fn CIN_RunCinematic(&self, handle: c_int) -> e_status {
        crate::cl_cin::CIN_RunCinematic_ri(handle)
    }
}

/*
============
CL_InitRef
============
*/
pub fn CL_InitRef(cl: &mut ClState) -> ComResult<()> {
    com_printf!(c"----- Initializing Renderer ----\n".as_ptr());

    let ret = renderer().get_ref_api(REF_API_VERSION, &CLIENT_REF_IMPORT);

    com_printf!(c"-------------------------------\n".as_ptr());

    let Some(re) = ret else {
        return com_err!(ERR_FATAL as c_int, c"Couldn't initialize refresh".as_ptr());
    };
    cl.re = Some(re);

    // unpause so the cgame definately gets a snapshot and renders a frame
    Cvar_Set(c"cl_paused", c"0")?;
    Ok(())
}

//===========================================================================================

pub fn CL_SetModel_f() -> ComResult<()> {
    let mut name = [0 as c_char; 256];

    let arg = Cmd_Argv(1);
    if !arg.to_bytes().is_empty() {
        Cvar_Set(c"model", &arg)?;
        Cvar_Set(c"headmodel", &arg)?;
    } else {
        Cvar_VariableStringBuffer(c"model", &mut name);
        com_printf!(c"model is set to %s\n".as_ptr(), name.as_ptr());
    }
    Ok(())
}

/*
====================
CL_Init
====================
*/
pub fn CL_Init() -> ComResult<()> {
    let mut g = enter();
    init(&mut g)
}

fn init(g: &mut ClGuard) -> ComResult<()> {
    com_printf!(c"----- Client Initialization -----\n".as_ptr());

    Con_Init()?;

    CL_ClearState(g);

    g.cls.state = CA_DISCONNECTED; // no longer CA_UNINITIALIZED

    g.cls.realtime = 0;
    g.sync_mirror();

    CL_InitInput()?;

    //
    // register our variables
    //
    cl_noprint.set(Some(Cvar_Get(c"cl_noprint", c"0", 0)?));
    cl_motd.set(Some(Cvar_Get(c"cl_motd", c"1", 0)?));
    cl_timeout.set(Some(Cvar_Get(c"cl_timeout", c"200", 0)?));
    cl_timeNudge.set(Some(Cvar_Get(c"cl_timeNudge", c"0", CVAR_TEMP)?));
    cl_shownet.set(Some(Cvar_Get(c"cl_shownet", c"0", CVAR_TEMP)?));
    cl_showSend.set(Some(Cvar_Get(c"cl_showSend", c"0", CVAR_TEMP)?));
    cl_showTimeDelta.set(Some(Cvar_Get(c"cl_showTimeDelta", c"0", CVAR_TEMP)?));
    cl_freezeDemo.set(Some(Cvar_Get(c"cl_freezeDemo", c"0", CVAR_TEMP)?));
    rcon_client_password.set(Some(Cvar_Get(c"rconPassword", c"", CVAR_TEMP)?));
    cl_activeAction.set(Some(Cvar_Get(c"activeAction", c"", CVAR_TEMP)?));
    cl_timedemo.set(Some(Cvar_Get(c"timedemo", c"0", 0)?));
    cl_avidemo.set(Some(Cvar_Get(c"cl_avidemo", c"0", 0)?));
    cl_forceavidemo.set(Some(Cvar_Get(c"cl_forceavidemo", c"0", 0)?));
    rconAddress.set(Some(Cvar_Get(c"rconAddress", c"", 0)?));
    cl_yawspeed.set(Some(Cvar_Get(c"cl_yawspeed", c"140", CVAR_ARCHIVE)?));
    cl_pitchspeed.set(Some(Cvar_Get(c"cl_pitchspeed", c"140", CVAR_ARCHIVE)?));
    cl_anglespeedkey.set(Some(Cvar_Get(c"cl_anglespeedkey", c"1.5", 0)?));
    cl_maxpackets.set(Some(Cvar_Get(c"cl_maxpackets", c"30", CVAR_ARCHIVE)?));
    cl_packetdup.set(Some(Cvar_Get(c"cl_packetdup", c"1", CVAR_ARCHIVE)?));
    cl_run.set(Some(Cvar_Get(c"cl_run", c"1", CVAR_ARCHIVE)?));
    cl_sensitivity.set(Some(Cvar_Get(c"sensitivity", c"5", CVAR_ARCHIVE)?));
    cl_mouseAccel.set(Some(Cvar_Get(c"cl_mouseAccel", c"0", CVAR_ARCHIVE)?));
    cl_freelook.set(Some(Cvar_Get(c"cl_freelook", c"1", CVAR_ARCHIVE)?));
    cl_showMouseRate.set(Some(Cvar_Get(c"cl_showmouserate", c"0", 0)?));
    cl_allowDownload.set(Some(Cvar_Get(c"cl_allowDownload", c"0", CVAR_ARCHIVE)?));
    cl_conXOffset.set(Some(Cvar_Get(c"cl_conXOffset", c"0", 0)?));
    cl_inGameVideo.set(Some(Cvar_Get(c"r_inGameVideo", c"1", CVAR_ARCHIVE)?));
    cl_serverStatusResendTime.set(Some(Cvar_Get(c"cl_serverStatusResendTime", c"750", 0)?));
    Cvar_Get(c"cg_autoswitch", c"1", CVAR_ARCHIVE)?;
    m_pitch.set(Some(Cvar_Get(c"m_pitch", c"0.022", CVAR_ARCHIVE)?));
    m_yaw.set(Some(Cvar_Get(c"m_yaw", c"0.022", CVAR_ARCHIVE)?));
    m_forward.set(Some(Cvar_Get(c"m_forward", c"0.25", CVAR_ARCHIVE)?));
    m_side.set(Some(Cvar_Get(c"m_side", c"0.25", CVAR_ARCHIVE)?));
    m_filter.set(Some(Cvar_Get(c"m_filter", c"0", CVAR_ARCHIVE)?));
    cl_motdString.set(Some(Cvar_Get(c"cl_motdString", c"", CVAR_ROM)?));
    Cvar_Get(c"cl_maxPing", c"800", CVAR_ARCHIVE)?;
    Cvar_Get(c"name", c"UnnamedPlayer", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"rate", c"3000", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"snaps", c"20", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"model", c"sarge", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"headmodel", c"sarge", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"team_model", c"james", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"team_headmodel", c"*james", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"g_redTeam", c"Stroggs", CVAR_SERVERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"g_blueTeam", c"Pagans", CVAR_SERVERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"color1", c"4", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"color2", c"5", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"handicap", c"100", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"teamtask", c"0", CVAR_USERINFO)?;
    Cvar_Get(c"sex", c"male", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"cl_anonymous", c"0", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"password", c"", CVAR_USERINFO)?;
    Cvar_Get(c"cg_predictItems", c"1", CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c"cg_viewsize", c"100", CVAR_ARCHIVE)?;

    //
    // register our commands
    //
    Cmd_AddCommand(c"cmd", CL_ForwardToServer_f);
    Cmd_AddCommand(c"configstrings", CL_Configstrings_f);
    Cmd_AddCommand(c"clientinfo", CL_Clientinfo_f);
    Cmd_AddCommand(c"snd_restart", CL_Snd_Restart_f);
    Cmd_AddCommand(c"vid_restart", CL_Vid_Restart_f);
    Cmd_AddCommand(c"disconnect", CL_Disconnect_f);
    Cmd_AddCommand(c"record", CL_Record_f);
    Cmd_AddCommand(c"demo", CL_PlayDemo_f);
    Cmd_AddCommand(c"cinematic", CL_PlayCinematic_f);
    Cmd_AddCommand(c"stoprecord", CL_StopRecord_f);
    Cmd_AddCommand(c"connect", CL_Connect_f);
    Cmd_AddCommand(c"reconnect", CL_Reconnect_f);
    Cmd_AddCommand(c"localservers", CL_LocalServers_f);
    Cmd_AddCommand(c"globalservers", CL_GlobalServers_f);
    Cmd_AddCommand(c"rcon", CL_Rcon_f);
    Cmd_AddCommand(c"setenv", CL_Setenv_f);
    Cmd_AddCommand(c"ping", CL_Ping_f);
    Cmd_AddCommand(c"serverstatus", CL_ServerStatus_f);
    Cmd_AddCommand(c"showip", CL_ShowIP_f);
    Cmd_AddCommand(c"fs_openedList", CL_OpenedPK3List_f);
    Cmd_AddCommand(c"fs_referencedList", CL_ReferencedPK3List_f);
    Cmd_AddCommand(c"model", CL_SetModel_f);
    CL_InitRef(g)?;

    SCR_Init(g)?;

    g.released(Cbuf_Execute)?;

    Cvar_Set(c"cl_running", c"1")?;

    com_printf!(c"----- Client Initialization Complete -----\n".as_ptr());
    Ok(())
}

/*
===============
CL_Shutdown

===============
*/
pub fn CL_Shutdown() -> ComResult<()> {
    let mut g = enter();
    com_printf!(c"----- CL_Shutdown -----\n".as_ptr());

    if g.shutdownRecursive != 0 {
        println!("shutdownRecursive shutdown");
        return Ok(());
    }
    g.shutdownRecursive = qtrue;

    disconnect(&mut g, true)?;

    S_Shutdown();
    CL_ShutdownRef(&mut g);

    CL_ShutdownUI(&mut g)?;

    Cmd_RemoveCommand(c"cmd");
    Cmd_RemoveCommand(c"configstrings");
    Cmd_RemoveCommand(c"userinfo");
    Cmd_RemoveCommand(c"snd_restart");
    Cmd_RemoveCommand(c"vid_restart");
    Cmd_RemoveCommand(c"disconnect");
    Cmd_RemoveCommand(c"record");
    Cmd_RemoveCommand(c"demo");
    Cmd_RemoveCommand(c"cinematic");
    Cmd_RemoveCommand(c"stoprecord");
    Cmd_RemoveCommand(c"connect");
    Cmd_RemoveCommand(c"localservers");
    Cmd_RemoveCommand(c"globalservers");
    Cmd_RemoveCommand(c"rcon");
    Cmd_RemoveCommand(c"setenv");
    Cmd_RemoveCommand(c"ping");
    Cmd_RemoveCommand(c"serverstatus");
    Cmd_RemoveCommand(c"showip");
    Cmd_RemoveCommand(c"model");

    Cvar_Set(c"cl_running", c"0")?;

    g.shutdownRecursive = qfalse;

    g.cls = clientStatic_t::default();

    com_printf!(c"-----------------------\n".as_ptr());
    Ok(())
}

pub fn CL_SetServerInfo(server: &mut serverInfo_t, info: Option<&CStr>, ping: c_int) {
    if let Some(info) = info {
        server.clients = c_atoi(&Info_ValueForKey(info, c"clients"));
        Q_strncpyz(&mut server.hostName[..MAX_NAME_LENGTH as usize], &Info_ValueForKey(info, c"hostname"));
        Q_strncpyz(&mut server.mapName[..MAX_NAME_LENGTH as usize], &Info_ValueForKey(info, c"mapname"));
        server.maxClients = c_atoi(&Info_ValueForKey(info, c"sv_maxclients"));
        Q_strncpyz(&mut server.game[..MAX_NAME_LENGTH as usize], &Info_ValueForKey(info, c"game"));
        server.gameType = c_atoi(&Info_ValueForKey(info, c"gametype"));
        server.netType = c_atoi(&Info_ValueForKey(info, c"nettype"));
        server.minPing = c_atoi(&Info_ValueForKey(info, c"minping"));
        server.maxPing = c_atoi(&Info_ValueForKey(info, c"maxping"));
        server.punkbuster = c_atoi(&Info_ValueForKey(info, c"punkbuster"));
    }
    server.ping = ping;
}

pub fn CL_SetServerInfoByAddress(cl: &mut ClState, from: netadr_t, info: Option<&CStr>, ping: c_int) {
    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, cl.cls.localServers[i].adr) != 0 {
            CL_SetServerInfo(&mut cl.cls.localServers[i], info, ping);
        }
    }

    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, cl.cls.mplayerServers[i].adr) != 0 {
            CL_SetServerInfo(&mut cl.cls.mplayerServers[i], info, ping);
        }
    }

    for i in 0..MAX_GLOBAL_SERVERS as usize {
        if NET_CompareAdr(from, cl.cls.globalServers[i].adr) != 0 {
            CL_SetServerInfo(&mut cl.cls.globalServers[i], info, ping);
        }
    }

    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, cl.cls.favoriteServers[i].adr) != 0 {
            CL_SetServerInfo(&mut cl.cls.favoriteServers[i], info, ping);
        }
    }
}

/*
===================
CL_ServerInfoPacket
===================
*/
fn server_info_packet(cl: &mut ClState, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    // one byte more than the C's, for its strncat (see the module doc)
    let mut info = [0 as c_char; MAX_INFO_STRING as usize + 1];

    let infoString = MSG_ReadString(msg)?;

    // if this isn't the correct protocol version, ignore it
    let prot = c_atoi(&Info_ValueForKey(&infoString, c"protocol"));
    if prot != PROTOCOL_VERSION {
        com_dprintf!(c"Different protocol info packet: %s\n".as_ptr(), infoString.as_ptr());
        return Ok(());
    }

    // iterate servers waiting for ping response
    for i in 0..MAX_PINGREQUESTS as usize {
        if cl.cl_pinglist[i].adr.port != 0
            && cl.cl_pinglist[i].time == 0
            && NET_CompareAdr(from, cl.cl_pinglist[i].adr) != 0
        {
            // calc ping time
            let time = cl.cls.realtime.wrapping_sub(cl.cl_pinglist[i].start).wrapping_add(1);
            cl.cl_pinglist[i].time = time;
            com_dprintf!(c"ping time %dms from %s\n".as_ptr(), time, NET_AdrToString(from).as_ptr());

            // save of info
            Q_strncpyz(&mut cl.cl_pinglist[i].info, &infoString);

            // tack on the net type
            // NOTE: make sure these types are in sync with the netnames strings in the UI
            let type_: c_int = match from.type_ {
                NA_BROADCAST | NA_IP => {
                    // str = "udp";
                    1
                }

                _ => {
                    // str = "???";
                    0
                }
            };
            Info_SetValueForKey(&mut cl.cl_pinglist[i].info, c"nettype", &va!(c"%d", type_));
            CL_SetServerInfoByAddress(cl, from, Some(&infoString), time);

            return Ok(());
        }
    }

    // if not just sent a local broadcast or pinging local servers
    if cl.cls.pingUpdateSource != AS_LOCAL {
        return Ok(());
    }

    let mut i = 0usize;
    while i < MAX_OTHER_SERVERS as usize {
        // empty slot
        if cl.cls.localServers[i].adr.port == 0 {
            break;
        }

        // avoid duplicate
        if NET_CompareAdr(from, cl.cls.localServers[i].adr) != 0 {
            return Ok(());
        }
        i += 1;
    }

    if i == MAX_OTHER_SERVERS as usize {
        com_dprintf!(c"MAX_OTHER_SERVERS hit, dropping infoResponse\n".as_ptr());
        return Ok(());
    }

    // add this to the list
    cl.cls.numlocalservers = i as c_int + 1;
    let server = &mut cl.cls.localServers[i];
    server.adr = from;
    server.clients = 0;
    server.hostName[0] = 0;
    server.mapName[0] = 0;
    server.maxClients = 0;
    server.maxPing = 0;
    server.minPing = 0;
    server.ping = -1;
    server.game[0] = 0;
    server.gameType = 0;
    server.netType = from.type_ as c_int;
    server.punkbuster = 0;

    Q_strncpyz(&mut info[..MAX_INFO_STRING as usize], &MSG_ReadString(msg)?);
    let l = len_of(&info);
    if l != 0 {
        if info[l - 1] != b'\n' as c_char {
            // strncat(info, "\n", sizeof(info))
            info[l] = b'\n' as c_char;
            info[l + 1] = 0;
        }
        com_printf!(c"%s: %s".as_ptr(), NET_AdrToString(from).as_ptr(), info.as_ptr());
    }
    Ok(())
}

/*
===================
CL_GetServerStatus
===================
*/
/// The slot (in cl_serverStatusList) for `from`'s status
pub fn CL_GetServerStatus(cl: &mut ClState, from: netadr_t) -> usize {
    for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
        if NET_CompareAdr(from, cl.cl_serverStatusList[i].address) != 0 {
            return i;
        }
    }
    for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
        if cl.cl_serverStatusList[i].retrieved != 0 {
            return i;
        }
    }
    let mut oldest: c_int = -1;
    let mut oldestTime: c_int = 0;
    for i in 0..MAX_SERVERSTATUSREQUESTS {
        if oldest == -1 || cl.cl_serverStatusList[i as usize].startTime < oldestTime {
            oldest = i;
            oldestTime = cl.cl_serverStatusList[i as usize].startTime;
        }
    }
    if oldest != -1 {
        return oldest as usize;
    }
    cl.serverStatusCount = cl.serverStatusCount.wrapping_add(1);
    (cl.serverStatusCount & (MAX_SERVERSTATUSREQUESTS - 1)) as usize
}

/// CL_ServerStatus: without an address resets all the requests; without a
/// string resets the one for the address; with both, takes the status if
/// it has come in (into `serverStatusString`) or asks for it
pub fn server_status(
    cl: &mut ClState,
    serverAddress: Option<&CStr>,
    serverStatusString: Option<&mut [c_char]>,
) -> ComResult<c_int> {
    let mut to = netadr_t::default();

    // if no server address then reset all server status requests
    let Some(serverAddress) = serverAddress else {
        for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
            cl.cl_serverStatusList[i].address.port = 0;
            cl.cl_serverStatusList[i].retrieved = qtrue;
        }
        return Ok(QFALSE);
    };
    // get the address
    if !string_to_adr(serverAddress, &mut to) {
        return Ok(QFALSE);
    }
    let idx = CL_GetServerStatus(cl, to);
    let serverStatus = &mut cl.cl_serverStatusList[idx];
    // if no server status string then reset the server status request for this address
    let Some(serverStatusString) = serverStatusString else {
        serverStatus.retrieved = qtrue;
        return Ok(QFALSE);
    };

    // if this server status request has the same address
    if NET_CompareAdr(to, serverStatus.address) != 0 {
        // if we recieved an response for this server status request
        if serverStatus.pending == 0 {
            Q_strncpyz(serverStatusString, cstr(&serverStatus.string));
            serverStatus.retrieved = qtrue;
            serverStatus.startTime = 0;
            return Ok(QTRUE);
        }
        // resend the request regularly
        else if serverStatus.startTime < Com_Milliseconds().wrapping_sub(cl_serverStatusResendTime.get().integer()) {
            serverStatus.print = qfalse;
            serverStatus.pending = qtrue;
            serverStatus.retrieved = qfalse;
            serverStatus.time = 0;
            serverStatus.startTime = Com_Milliseconds();
            net_out_of_band_print!(NS_CLIENT, to, c"getstatus".as_ptr());
            return Ok(QFALSE);
        }
    }
    // if retrieved
    else if serverStatus.retrieved != 0 {
        serverStatus.address = to;
        serverStatus.print = qfalse;
        serverStatus.pending = qtrue;
        serverStatus.retrieved = qfalse;
        serverStatus.startTime = Com_Milliseconds();
        serverStatus.time = 0;
        net_out_of_band_print!(NS_CLIENT, to, c"getstatus".as_ptr());
        return Ok(QFALSE);
    }
    Ok(QFALSE)
}

/// sscanf(s, "%d %d", &a, &b): the numbers it stores (0 for one it doesn't)
fn scan_two_ints(s: &[u8]) -> (c_int, c_int) {
    fn one(s: &[u8], p: &mut usize) -> Option<c_int> {
        while s.get(*p).is_some_and(|b| b.is_ascii_whitespace()) {
            *p += 1;
        }
        let start = *p;
        let neg = match s.get(*p) {
            Some(b'-') => {
                *p += 1;
                true
            }
            Some(b'+') => {
                *p += 1;
                false
            }
            _ => false,
        };
        let digits = *p;
        let mut v: i64 = 0;
        while let Some(d) = s.get(*p).filter(|b| b.is_ascii_digit()) {
            v = v.saturating_mul(10).saturating_add((d - b'0') as i64);
            *p += 1;
        }
        if *p == digits {
            *p = start;
            return None;
        }
        Some((if neg { -v } else { v }) as c_int)
    }
    let mut p = 0;
    let Some(a) = one(s, &mut p) else { return (0, 0) };
    match one(s, &mut p) {
        Some(b) => (a, b),
        None => (a, 0),
    }
}

/*
===================
CL_ServerStatusResponse
===================
*/
fn server_status_response(cl: &mut ClState, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    const SIZE: usize = BIG_INFO_STRING as usize;

    let Some(idx) = (0..MAX_SERVERSTATUSREQUESTS as usize)
        .find(|&i| NET_CompareAdr(from, cl.cl_serverStatusList[i].address) != 0)
    else {
        // if we didn't request this server status
        return Ok(());
    };
    let serverStatus = &mut cl.cl_serverStatusList[idx];

    let s = MSG_ReadStringLine(msg)?;

    com_sprintf!(&mut serverStatus.string[..SIZE], c"%s", &s);

    if serverStatus.print != 0 {
        com_printf!(c"Server settings:\n".as_ptr());
        // print cvars
        let sb = s.to_bytes();
        let at = |p: usize| sb.get(p).copied().unwrap_or(0);
        let mut p = 0usize;
        while at(p) != 0 {
            let mut i = 0;
            while i < 2 && at(p) != 0 {
                if at(p) == b'\\' {
                    p += 1;
                }
                let mut l = 0usize;
                while at(p) != 0 {
                    info[l] = at(p) as c_char;
                    l += 1;
                    if l >= MAX_INFO_STRING as usize - 1 {
                        break;
                    }
                    p += 1;
                    if at(p) == b'\\' {
                        break;
                    }
                }
                info[l] = 0;
                if i != 0 {
                    com_printf!(c"%s\n".as_ptr(), info.as_ptr());
                } else {
                    com_printf!(c"%-24s".as_ptr(), info.as_ptr());
                }
                i += 1;
            }
        }
    }

    let len = len_of(&serverStatus.string);
    com_sprintf!(&mut serverStatus.string[len..SIZE], c"\\");

    if serverStatus.print != 0 {
        com_printf!(c"\nPlayers:\n".as_ptr());
        com_printf!(c"num: score: ping: name:\n".as_ptr());
    }
    let mut i: c_int = 0;
    let mut s = MSG_ReadStringLine(msg)?;
    while !s.to_bytes().is_empty() {
        let len = len_of(&serverStatus.string);
        com_sprintf!(&mut serverStatus.string[len..SIZE], c"\\%s", &s);

        if serverStatus.print != 0 {
            let sb = s.to_bytes();
            let (score, ping) = scan_two_ints(sb);
            let name = sb
                .iter()
                .position(|&b| b == b' ')
                .and_then(|a| sb[a + 1..].iter().position(|&b| b == b' ').map(|b| a + 1 + b));
            let name = match name {
                Some(b) => cs_of(&sb[b + 1..]),
                None => c"unknown".to_owned(),
            };
            com_printf!(c"%-2d   %-3d    %-3d   %s\n".as_ptr(), i, score, ping, name.as_ptr());
        }
        s = MSG_ReadStringLine(msg)?;
        i += 1;
    }
    let len = len_of(&serverStatus.string);
    com_sprintf!(&mut serverStatus.string[len..SIZE], c"\\");

    serverStatus.time = Com_Milliseconds();
    serverStatus.address = from;
    serverStatus.pending = qfalse;
    if serverStatus.print != 0 {
        serverStatus.retrieved = qtrue;
    }
    Ok(())
}

/*
==================
CL_LocalServers_f
==================
*/
pub fn CL_LocalServers_f() -> ComResult<()> {
    let mut g = enter();
    com_printf!(c"Scanning for servers on the local network...\n".as_ptr());

    // reset the list, waiting for response
    g.cls.numlocalservers = 0;
    g.cls.pingUpdateSource = AS_LOCAL;

    for i in 0..MAX_OTHER_SERVERS as usize {
        let b = g.cls.localServers[i].visible;
        g.cls.localServers[i] = serverInfo_t::default();
        g.cls.localServers[i].visible = b;
    }
    let mut to = netadr_t::default();

    // The 'xxx' in the message is a challenge that will be echoed back
    // by the server.  We don't care about that here, but master servers
    // can use that to prevent spoofed server responses from invalid ip
    let message = b"\xff\xff\xff\xffgetinfo xxx";

    // send each message twice in case one is dropped
    for _ in 0..2 {
        // send a broadcast packet on each server port
        // we support multiple server ports so a single machine
        // can nicely run multiple servers
        for j in 0..NUM_SERVER_PORTS {
            to.port = BigShort((PORT_SERVER + j) as i16) as u16;

            to.type_ = NA_BROADCAST;
            NET_SendPacket(NS_CLIENT, message, to);
        }
    }
    Ok(())
}

/*
==================
CL_GlobalServers_f
==================
*/
pub fn CL_GlobalServers_f() -> ComResult<()> {
    let mut g = enter();
    // uninitialised in the C where the master's name doesn't resolve
    let mut to = netadr_t::default();

    if Cmd_Argc() < 3 {
        com_printf!(c"usage: globalservers <master# 0-1> <protocol> [keywords]\n".as_ptr());
        return Ok(());
    }

    g.cls.masterNum = c_atoi(&Cmd_Argv(1));

    com_printf!(c"Requesting servers from the master...\n".as_ptr());

    // reset the list, waiting for response
    // -1 is used to distinguish a "no response"

    if g.cls.masterNum == 1 {
        string_to_adr(c"master.quake3arena.com", &mut to);
        g.cls.nummplayerservers = -1;
        g.cls.pingUpdateSource = AS_MPLAYER;
    } else {
        string_to_adr(c"master.quake3arena.com", &mut to);
        g.cls.numglobalservers = -1;
        g.cls.pingUpdateSource = AS_GLOBAL;
    }
    to.type_ = NA_IP;
    to.port = BigShort(PORT_MASTER as i16) as u16;

    // sprintf( command, "getservers %s", Cmd_Argv(2) ), bounded (see the
    // module doc)
    let mut command: Vec<u8> = Vec::new();
    cat_bounded(&mut command, b"getservers ", 1024);
    cat_bounded(&mut command, Cmd_Argv(2).to_bytes(), 1024);

    // tack on keywords
    let count = Cmd_Argc();
    for i in 3..count {
        cat_bounded(&mut command, b" ", 1024);
        cat_bounded(&mut command, Cmd_Argv(i).to_bytes(), 1024);
    }

    // if we are a demo, automatically add a "demo" keyword
    if Cvar_VariableValue(c"fs_restrict") != 0.0 {
        cat_bounded(&mut command, b" demo", 1024);
    }

    // the command is the format (see the module doc)
    let command = cs_of(&command);
    if format_without_conversions(command.to_bytes()) {
        net_out_of_band_print!(NS_SERVER, to, command.as_ptr());
    } else {
        net_out_of_band_print!(NS_SERVER, to, c"%s".as_ptr(), command.as_ptr());
    }
    Ok(())
}

/*
==================
CL_GetPing
==================
*/
/// Ping `n`'s address into `buf` and its ping time into `pingtime` (0
/// while it has not timed out or answered)
pub fn CL_GetPing(cl: &mut ClState, n: c_int, buf: &mut [c_char], pingtime: &mut c_int) {
    // n is the UI's, unchecked in the C (see the module doc)
    if !(0..MAX_PINGREQUESTS).contains(&n) || cl.cl_pinglist[n as usize].adr.port == 0 {
        // empty slot
        if let Some(b) = buf.first_mut() {
            *b = 0;
        }
        *pingtime = 0;
        return;
    }
    let p = cl.cl_pinglist[n as usize];

    Q_strncpyz(buf, &NET_AdrToString(p.adr));

    let mut time = p.time;
    if time == 0 {
        // check for timeout
        time = cl.cls.realtime.wrapping_sub(p.start);
        let mut maxPing = Cvar_VariableIntegerValue(c"cl_maxPing");
        if maxPing < 100 {
            maxPing = 100;
        }
        if time < maxPing {
            // not timed out yet
            time = 0;
        }
    }

    CL_SetServerInfoByAddress(cl, p.adr, Some(cstr(&p.info)), p.time);

    *pingtime = time;
}

pub fn get_ping_info(cl: &mut ClState, n: c_int, buf: &mut [c_char]) {
    // n unchecked in the C (see the module doc)
    if !(0..MAX_PINGREQUESTS).contains(&n) || cl.cl_pinglist[n as usize].adr.port == 0 {
        // empty slot
        if let Some(b) = buf.first_mut() {
            *b = 0;
        }
        return;
    }

    Q_strncpyz(buf, cstr(&cl.cl_pinglist[n as usize].info));
}

/*
==================
CL_ClearPing
==================
*/
pub fn clear_ping(cl: &mut ClState, n: c_int) {
    if n < 0 || n >= MAX_PINGREQUESTS {
        return;
    }

    cl.cl_pinglist[n as usize].adr.port = 0;
}

/*
==================
CL_GetPingQueueCount
==================
*/
pub fn get_ping_queue_count(cl: &ClState) -> c_int {
    let mut count = 0;

    for p in cl.cl_pinglist.iter() {
        if p.adr.port != 0 {
            count += 1;
        }
    }

    count
}

/*
==================
CL_GetFreePing
==================
*/
/// The slot (in cl_pinglist) of a free ping, or the oldest
pub fn CL_GetFreePing(cl: &mut ClState) -> usize {
    for i in 0..MAX_PINGREQUESTS as usize {
        let pingptr = &mut cl.cl_pinglist[i];
        // find free ping slot
        if pingptr.adr.port != 0 {
            if pingptr.time == 0 {
                if cl.cls.realtime.wrapping_sub(pingptr.start) < 500 {
                    // still waiting for response
                    continue;
                }
            } else if pingptr.time < 500 {
                // results have not been queried
                continue;
            }
        }

        // clear it
        pingptr.adr.port = 0;
        return i;
    }

    // use oldest entry
    let mut best = 0usize;
    let mut oldest = c_int::MIN;
    for i in 0..MAX_PINGREQUESTS as usize {
        // scan for oldest
        let time = cl.cls.realtime.wrapping_sub(cl.cl_pinglist[i].start);
        if time > oldest {
            oldest = time;
            best = i;
        }
    }

    best
}

/*
==================
CL_Ping_f
==================
*/
pub fn CL_Ping_f() -> ComResult<()> {
    let mut g = enter();
    let mut to = netadr_t::default();

    if Cmd_Argc() != 2 {
        com_printf!(c"usage: ping [server]\n".as_ptr());
        return Ok(());
    }

    let server = Cmd_Argv(1);

    if !string_to_adr(&server, &mut to) {
        return Ok(());
    }

    let pingptr = CL_GetFreePing(&mut g);

    let start = g.cls.realtime;
    let p = &mut g.cl_pinglist[pingptr];
    p.adr = to;
    p.start = start;
    p.time = 0;

    CL_SetServerInfoByAddress(&mut g, to, None, 0);

    net_out_of_band_print!(NS_CLIENT, to, c"getinfo xxx".as_ptr());
    Ok(())
}

/*
==================
CL_UpdateVisiblePings_f
==================
*/
pub fn CL_UpdateVisiblePings_f(cl: &mut ClState, source: c_int) -> c_int {
    let mut buff = [0 as c_char; MAX_STRING_CHARS as usize];
    let mut status = QFALSE;

    if source < 0 || source > AS_FAVORITES {
        return QFALSE;
    }

    cl.cls.pingUpdateSource = source;

    let mut slots = get_ping_queue_count(cl);
    if slots < MAX_PINGREQUESTS {
        let cls = &mut cl.cls;
        let pinglist = &mut cl.cl_pinglist;
        // the C first sets max to MAX_GLOBAL_SERVERS or MAX_OTHER_SERVERS,
        // which every case below overwrites; len is the array's, which the
        // C doesn't check (see the module doc)
        let (server, len, max): (&mut [serverInfo_t], c_int, c_int) = match source {
            AS_LOCAL => (&mut cls.localServers[..], MAX_OTHER_SERVERS, cls.numlocalservers),
            AS_MPLAYER => (&mut cls.mplayerServers[..], MAX_OTHER_SERVERS, cls.nummplayerservers),
            AS_GLOBAL => (&mut cls.globalServers[..], MAX_GLOBAL_SERVERS, cls.numglobalservers),
            // AS_FAVORITES
            _ => (&mut cls.favoriteServers[..], MAX_OTHER_SERVERS, cls.numfavoriteservers),
        };
        let mut i: c_int = 0;
        while i < max && i < len {
            let si = &mut server[i as usize];
            if si.visible != 0 {
                if si.ping == -1 {
                    if slots >= MAX_PINGREQUESTS {
                        break;
                    }
                    let mut j = 0usize;
                    while j < MAX_PINGREQUESTS as usize {
                        if pinglist[j].adr.port == 0 {
                            j += 1;
                            continue;
                        }
                        if NET_CompareAdr(pinglist[j].adr, si.adr) != 0 {
                            // already on the list
                            break;
                        }
                        j += 1;
                    }
                    if j >= MAX_PINGREQUESTS as usize {
                        status = QTRUE;
                        j = 0;
                        while j < MAX_PINGREQUESTS as usize {
                            if pinglist[j].adr.port == 0 {
                                break;
                            }
                            j += 1;
                        }
                        pinglist[j].adr = si.adr;
                        pinglist[j].start = cls.realtime;
                        pinglist[j].time = 0;
                        net_out_of_band_print!(NS_CLIENT, pinglist[j].adr, c"getinfo xxx".as_ptr());
                        slots += 1;
                    }
                }
                // if the server has a ping higher than cl_maxPing or
                // the ping packet got lost
                else if si.ping == 0 {
                    // if we are updating global servers
                    if source == AS_GLOBAL {
                        //
                        if cls.numGlobalServerAddresses > 0 {
                            // overwrite this server with one from the additional global servers
                            cls.numGlobalServerAddresses -= 1;
                            CL_InitServerInfo(si, &cls.globalServerAddresses[cls.numGlobalServerAddresses as usize]);
                            // NOTE: the server[i].visible flag stays untouched
                        }
                    }
                }
            }
            i += 1;
        }
    }

    if slots != 0 {
        status = QTRUE;
    }
    for i in 0..MAX_PINGREQUESTS {
        if cl.cl_pinglist[i as usize].adr.port == 0 {
            continue;
        }
        let mut pingTime: c_int = 0;
        CL_GetPing(cl, i, &mut buff, &mut pingTime);
        if pingTime != 0 {
            clear_ping(cl, i);
            status = QTRUE;
        }
    }

    status
}

/*
==================
CL_ServerStatus_f
==================
*/
pub fn CL_ServerStatus_f() -> ComResult<()> {
    let mut g = enter();
    let mut to = netadr_t::default();

    let server = if Cmd_Argc() != 2 {
        if g.cls.state != CA_ACTIVE || g.clc.demoplaying != 0 {
            com_printf!(c"Not connected to a server.\n".as_ptr());
            com_printf!(c"Usage: serverstatus [server]\n".as_ptr());
            return Ok(());
        }
        cstr(&g.cls.servername).to_owned()
    } else {
        Cmd_Argv(1)
    };

    if !string_to_adr(&server, &mut to) {
        return Ok(());
    }

    net_out_of_band_print!(NS_CLIENT, to, c"getstatus".as_ptr());

    let idx = CL_GetServerStatus(&mut g, to);
    let serverStatus = &mut g.cl_serverStatusList[idx];
    serverStatus.address = to;
    serverStatus.print = qtrue;
    serverStatus.pending = qtrue;
    Ok(())
}

/*
==================
CL_ShowIP_f
==================
*/
pub fn CL_ShowIP_f() -> ComResult<()> {
    platform().show_ip();
    Ok(())
}

/*
=================
bool CL_CDKeyValidate

An empty checksum is none (qcommon passes "" for the C's NULL).
=================
*/
pub fn CL_CDKeyValidate(key: &CStr, checksum: Option<&CStr>) -> bool {
    let checksum = checksum.filter(|c| !c.to_bytes().is_empty()); // "" is none
    let key = key.to_bytes();
    if key.len() as c_int != CDKEY_LEN {
        return false;
    }

    if checksum.is_some_and(|c| c.to_bytes().len() as c_int != CDCHKSUM_LEN) {
        return false;
    }

    let mut sum: u8 = 0;
    // for loop gets rid of conditional assignment warning
    for &k in key {
        let mut ch = k;
        if ch.is_ascii_lowercase() {
            ch -= 32;
        }
        match ch {
            b'2' | b'3' | b'7' | b'A' | b'B' | b'C' | b'D' | b'G' | b'H' | b'J' | b'L' | b'P' | b'R' | b'S' | b'T'
            | b'W' => {
                sum = sum.wrapping_add(ch);
                continue;
            }
            _ => {
                return false;
            }
        }
    }

    let chs = cs_of(format!("{:02x}", sum).as_bytes());

    match checksum {
        Some(checksum) => Q_stricmp(&chs, checksum) == 0,
        None => true,
    }
}
