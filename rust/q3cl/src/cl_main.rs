//! cl_main.c: the client main loop. Reliable commands, demo recording and
//! playback, connecting (challenge, connect, authorization, the motd),
//! downloads, the connectionless packets (server lists, info and status
//! responses), pings, CL_Frame, the renderer's import table, CL_Init and
//! CL_Shutdown. It defines the client's state: `cls`, `clc`, `cl`, `re`,
//! `cgvm` and the client cvars.
//!
//! Ported line for line. The int/float mixes keep the C's conversions
//! (`(int)` of a float through c_ftoi); BigShort is ShortSwap (x86).
//!
//! Found in the C (bounds the port stops at):
//! - CL_Record_f's automatic name passes the 64-byte static demoName to
//!   CL_DemoFilename, whose Com_sprintf is told the buffer is MAX_OSPATH
//!   bytes: Q_strncpyz's strncpy zero-fills 4095 bytes, far past demoName.
//!   The port formats into a MAX_OSPATH buffer and copies the name into
//!   demoName (same bytes in demoName).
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
//!   dead frame; the port putenv's a heap copy (kept for good).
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
//!   the port calls them in that order.
//! - CL_GetPing and CL_GetPingInfo index cl_pinglist
//!   with the UI's n unchecked; the port treats an n outside it as an empty
//!   slot.
//! - CL_UpdateVisiblePings_f walks the server list to its count with no
//!   check against the array; the port stops at the array's end.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::mem::{size_of, zeroed};
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_cgame::{CL_InitCGame, CL_SetCGameTime, CL_ShutdownCGame};
use crate::cl_cin::{CIN_UploadCinematic, CL_PlayCinematic_f, SCR_RunCinematic, SCR_StopCinematic};
use crate::cl_console::{Con_Close, Con_Init, Con_RunConsole, CON};
use crate::cl_input::{cl_anglespeedkey, cl_pitchspeed, cl_run, cl_yawspeed, CL_InitInput, CL_SendCmd, CL_WritePacket};
use crate::cl_keys::KEYS;
use crate::cl_net_chan::CL_Netchan_Process;
use crate::cl_parse::CL_ParseServerMessage;
use crate::cl_scrn::{cl_timegraph, SCR_DebugGraph, SCR_Init, SCR_UpdateScreen};
use crate::cl_ui::{CL_InitUI, CL_ShutdownUI};
use crate::shared::*;
use crate::snd_dma::{
    S_BeginRegistration, S_ClearSoundBuffer, S_DisableSounds, S_Init, S_Shutdown, S_StopAllSounds, S_Update,
};

extern "C-unwind" {
    fn putenv(string: *mut c_char) -> c_int;
    fn getenv(name: *const c_char) -> *mut c_char;
    fn printf(fmt: *const c_char, ...) -> c_int;
}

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

/// The client's globals: cl_main.c's cls, cl, clc, cgvm, re, the ping and
/// server status lists, and the other client files' globals and function
/// statics (uivm, cl_connectedToPureServer, CL_GetServerCommand's
/// bigConfigString, cl_scrn.c's debug graph and flags, cl_net_chan.c's
/// newsize).
pub struct Client {
    pub cls: clientStatic_t,
    pub cl: clientActive_t,
    pub clc: clientConnection_t,
    pub cgvm: *mut qcommon::vm::Vm,
    pub uivm: *mut qcommon::vm::Vm,
    /// The renderer's entry points (from GetRefAPI), while it is up
    pub re: Option<&'static dyn RefExport>,
    pub cl_pinglist: [ping_t; MAX_PINGREQUESTS as usize],
    /// serverStatus_t: cl_main.c's own typedef, in types.rs
    pub cl_serverStatusList: [serverStatus_t; MAX_SERVERSTATUSREQUESTS as usize],
    pub serverStatusCount: c_int,
    /// CL_Record_f's (the C's file static, a compiler bug workaround)
    pub demoName: [c_char; MAX_QPATH as usize],
    /// CL_Shutdown's `static qboolean recursive`
    pub shutdownRecursive: qboolean,
    pub cl_connectedToPureServer: c_int,
    /// CL_GetServerCommand's `static char bigConfigString[BIG_INFO_STRING]`
    pub bigConfigString: [c_char; BIG_INFO_STRING as usize],
    pub scr_initialized: qboolean,
    /// SCR_UpdateScreen's `static int recursive`
    pub scrRecursive: c_int,
    /// the debug graph (cl_scrn.c's current and values)
    pub graphCurrent: c_int,
    pub graphValues: [graphsamp_t; 1024],
    pub newsize: c_int,
}

pub static CLIENT: Global<Client> = Global::new(unsafe { zeroed() });

/// The client's globals as a place, for the code that can be re-entered
/// (through a VM call, a command, the event loop) and so takes no
/// reference that would live across the call
macro_rules! client {
    () => {
        (*crate::cl_main::CLIENT.as_ptr())
    };
}
pub(crate) use client;

/// BigShort (x86: a swap)
#[inline]
fn BigShort(l: i16) -> i16 {
    ShortSwap(l)
}

/// The C's strcat into a buffer of `size` bytes, stopping at the bound
/// where the C would overrun it (cut, still terminated).
unsafe fn strcat_bounded(dest: *mut c_char, src: *const c_char, size: usize) {
    let l = strlen(dest);
    if l + 1 >= size {
        return;
    }
    strcpy_bounded(dest.add(l), src, size - l);
}

/// Whether a string is safe to pass as a printf format: every '%' is "%%".
unsafe fn format_without_conversions(mut s: *const c_char) -> bool {
    while *s != 0 {
        if *s == b'%' as c_char {
            if *s.add(1) != b'%' as c_char {
                return false;
            }
            s = s.add(1);
        }
        s = s.add(1);
    }
    true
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
pub unsafe fn CL_AddReliableCommand(cmd: *const c_char) -> ComResult<()> {
    // if we would be losing an old command that hasn't been acknowledged,
    // we must drop the connection
    if client!().clc.reliableSequence.wrapping_sub(client!().clc.reliableAcknowledge) > MAX_RELIABLE_COMMANDS {
        return com_err!(ERR_DROP as c_int, c!("Client command overflow"));
    }
    client!().clc.reliableSequence = client!().clc.reliableSequence.wrapping_add(1);
    let index = (client!().clc.reliableSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    Q_strncpyz(
        client!().clc.reliableCommands[index].as_mut_ptr(),
        cmd,
        size_of::<[c_char; MAX_STRING_CHARS as usize]>() as c_int,
    );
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
pub unsafe fn CL_WriteDemoMessage(msg: &mut msg_t, headerBytes: c_int) -> ComResult<()> {
    write_demo_message(CLIENT.get(), msg, headerBytes)
}

pub unsafe fn write_demo_message(ctx: &mut Client, msg: &mut msg_t, headerBytes: c_int) -> ComResult<()> {
    // write the packet sequence
    let mut len = ctx.clc.serverMessageSequence;
    let mut swlen = LittleLong(len);
    FS_Write(addr_of!(swlen) as *const c_void, 4, ctx.clc.demofile)?;

    // skip the packet sequencing information
    len = (*msg).cursize.wrapping_sub(headerBytes);
    swlen = LittleLong(len);
    FS_Write(addr_of!(swlen) as *const c_void, 4, ctx.clc.demofile)?;
    FS_Write((*msg).data.offset(headerBytes as isize) as *const c_void, len, ctx.clc.demofile)?;
    Ok(())
}

/*
====================
CL_StopRecording_f

stop recording a demo
====================
*/
pub unsafe fn CL_StopRecord_f() -> ComResult<()> {
    if client!().clc.demorecording == 0 {
        com_printf!(c!("Not recording a demo.\n"));
        return Ok(());
    }

    // finish up
    let len: c_int = -1;
    FS_Write(addr_of!(len) as *const c_void, 4, client!().clc.demofile)?;
    FS_Write(addr_of!(len) as *const c_void, 4, client!().clc.demofile)?;
    FS_FCloseFile(client!().clc.demofile)?;
    client!().clc.demofile = 0;
    client!().clc.demorecording = qfalse;
    client!().clc.spDemoRecording = qfalse;
    com_printf!(c!("Stopped demo.\n"));
    Ok(())
}

/*
==================
CL_DemoFilename
==================
*/
pub unsafe fn CL_DemoFilename(mut number: c_int, fileName: *mut c_char) {
    if !(0..=9999).contains(&number) {
        com_sprintf!(fileName, MAX_OSPATH, c!("demo9999.tga"));
        return;
    }

    let a = number / 1000;
    number -= a * 1000;
    let b = number / 100;
    number -= b * 100;
    let c = number / 10;
    number -= c * 10;
    let d = number;

    com_sprintf!(fileName, MAX_OSPATH, c!("demo%i%i%i%i"), a, b, c, d);
}

/*
====================
CL_Record_f

record <demoname>

Begins recording a demo from the current position
====================
*/
pub unsafe fn CL_Record_f() -> ComResult<()> {
    let mut name = [0 as c_char; MAX_OSPATH as usize];
    let mut bufData = [0u8; MAX_MSGLEN as usize];
    let mut buf: msg_t = zeroed();
    let mut len: c_int;
    let mut nullstate: entityState_t = zeroed();
    let mut s: *mut c_char;

    if Cmd_Argc() > 2 {
        com_printf!(c!("record <demoname>\n"));
        return Ok(());
    }

    if client!().clc.demorecording != 0 {
        if client!().clc.spDemoRecording == 0 {
            com_printf!(c!("Already recording.\n"));
        }
        return Ok(());
    }

    if client!().cls.state != CA_ACTIVE {
        com_printf!(c!("You must be in a level to record.\n"));
        return Ok(());
    }

    // sync 0 doesn't prevent recording, so not forcing it off .. everyone does g_sync 1 ; record ; g_sync 0 ..
    if Cvar_VariableValue(c!("g_synchronousClients")) == 0.0 {
        com_printf!(c!("^3WARNING: You should set 'g_synchronousClients 1' for smoother demo recording\n"));
    }

    if Cmd_Argc() == 2 {
        s = Cmd_Argv(1);
        Q_strncpyz(client!().demoName.as_mut_ptr(), s, size_of::<[c_char; MAX_QPATH as usize]>() as c_int);
        com_sprintf!(
            name.as_mut_ptr(),
            size_of::<[c_char; MAX_OSPATH as usize]>() as c_int,
            c!("demos/%s.dm_%d"),
            client!().demoName.as_ptr(),
            PROTOCOL_VERSION,
        );
    } else {
        // scan for a free demo name
        let mut number = 0;
        while number <= 9999 {
            // CL_DemoFilename is told the buffer is MAX_OSPATH bytes (see
            // the module doc): format into one that is, then copy
            let mut fileName = [0 as c_char; MAX_OSPATH as usize];
            CL_DemoFilename(number, fileName.as_mut_ptr());
            Q_strncpyz(
                client!().demoName.as_mut_ptr(),
                fileName.as_ptr(),
                size_of::<[c_char; MAX_QPATH as usize]>() as c_int,
            );
            com_sprintf!(
                name.as_mut_ptr(),
                size_of::<[c_char; MAX_OSPATH as usize]>() as c_int,
                c!("demos/%s.dm_%d"),
                client!().demoName.as_ptr(),
                PROTOCOL_VERSION,
            );

            len = FS_ReadFile(name.as_ptr(), null_mut())?;
            if len <= 0 {
                break; // file doesn't exist
            }
            number += 1;
        }
    }

    // open the demo file

    com_printf!(c!("recording to %s.\n"), name.as_ptr());
    client!().clc.demofile = FS_FOpenFileWrite(name.as_ptr())?;
    if client!().clc.demofile == 0 {
        com_printf!(c!("ERROR: couldn't open.\n"));
        return Ok(());
    }
    client!().clc.demorecording = qtrue;
    if Cvar_VariableValue(c!("ui_recordSPDemo")) != 0.0 {
        client!().clc.spDemoRecording = qtrue;
    } else {
        client!().clc.spDemoRecording = qfalse;
    }

    Q_strncpyz(
        client!().clc.demoName.as_mut_ptr(),
        client!().demoName.as_ptr(),
        size_of::<[c_char; MAX_QPATH as usize]>() as c_int,
    );

    // don't start saving messages until a non-delta compressed message is received
    client!().clc.demowaiting = qtrue;

    // write out the gamestate message
    MSG_Init(&mut buf, bufData.as_mut_ptr(), size_of::<[u8; MAX_MSGLEN as usize]>() as c_int);
    MSG_Bitstream(&mut buf);

    // NOTE, MRE: all server->client messages now acknowledge
    MSG_WriteLong(&mut buf, client!().clc.reliableSequence)?;

    MSG_WriteByte(&mut buf, svc_gamestate as c_int)?;
    MSG_WriteLong(&mut buf, client!().clc.serverCommandSequence)?;

    // configstrings
    for i in 0..MAX_CONFIGSTRINGS as usize {
        if client!().cl.gameState.stringOffsets[i] == 0 {
            continue;
        }
        s = client!().cl.gameState.stringData.as_mut_ptr().offset(client!().cl.gameState.stringOffsets[i] as isize);
        MSG_WriteByte(&mut buf, svc_configstring as c_int)?;
        MSG_WriteShort(&mut buf, i as c_int)?;
        MSG_WriteBigString(&mut buf, CStr::from_ptr(s))?;
    }

    // baselines
    Com_Memset(addr_of_mut!(nullstate) as *mut c_void, 0, size_of::<entityState_t>());
    for i in 0..MAX_GENTITIES as usize {
        let ent: *mut entityState_t = &mut client!().cl.entityBaselines[i];
        if (*ent).number == 0 {
            continue;
        }
        MSG_WriteByte(&mut buf, svc_baseline as c_int)?;
        MSG_WriteDeltaEntity(&mut buf, Some(&nullstate), Some(&*ent), true)?;
    }

    MSG_WriteByte(&mut buf, svc_EOF as c_int)?;

    // finished writing the gamestate stuff

    // write the client num
    MSG_WriteLong(&mut buf, client!().clc.clientNum)?;
    // write the checksum feed
    MSG_WriteLong(&mut buf, client!().clc.checksumFeed)?;

    // finished writing the client packet
    MSG_WriteByte(&mut buf, svc_EOF as c_int)?;

    // write it to the demo file
    len = LittleLong(client!().clc.serverMessageSequence.wrapping_sub(1));
    FS_Write(addr_of!(len) as *const c_void, 4, client!().clc.demofile)?;

    len = LittleLong(buf.cursize);
    FS_Write(addr_of!(len) as *const c_void, 4, client!().clc.demofile)?;
    FS_Write(buf.data as *const c_void, buf.cursize, client!().clc.demofile)?;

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
pub unsafe fn CL_DemoCompleted() -> ComResult<()> {
    if cl_timedemo.try_get().is_some_and(|c| c.integer() != 0) {
        let time = Sys_Milliseconds().wrapping_sub(client!().clc.timeDemoStart);
        if time > 0 {
            com_printf!(
                c!("%i frames, %3.1f seconds: %3.1f fps\n"),
                client!().clc.timeDemoFrames,
                time as f64 / 1000.0,
                client!().clc.timeDemoFrames as f64 * 1000.0 / time as f64,
            );
        }
    }

    CL_Disconnect(QTRUE)?;
    CL_NextDemo()?;
    Ok(())
}

/*
=================
CL_ReadDemoMessage
=================
*/
pub unsafe fn CL_ReadDemoMessage() -> ComResult<()> {
    let mut buf: msg_t = zeroed();
    let mut bufData = [0u8; MAX_MSGLEN as usize];
    let mut s: c_int = 0;

    if client!().clc.demofile == 0 {
        CL_DemoCompleted()?;
        return Ok(());
    }

    // get the sequence number
    let mut r = FS_Read(addr_of_mut!(s) as *mut c_void, 4, client!().clc.demofile)?;
    if r != 4 {
        CL_DemoCompleted()?;
        return Ok(());
    }
    client!().clc.serverMessageSequence = LittleLong(s);

    // init the message
    MSG_Init(&mut buf, bufData.as_mut_ptr(), size_of::<[u8; MAX_MSGLEN as usize]>() as c_int);

    // get the length
    r = FS_Read(addr_of_mut!(buf.cursize) as *mut c_void, 4, client!().clc.demofile)?;
    if r != 4 {
        CL_DemoCompleted()?;
        return Ok(());
    }
    buf.cursize = LittleLong(buf.cursize);
    if buf.cursize == -1 {
        CL_DemoCompleted()?;
        return Ok(());
    }
    if buf.cursize > buf.maxsize {
        return com_err!(ERR_DROP as c_int, c!("CL_ReadDemoMessage: demoMsglen > MAX_MSGLEN"));
    }
    // a negative length: see the module doc
    if buf.cursize < 0 {
        com_printf!(c!("Demo file was truncated.\n"));
        CL_DemoCompleted()?;
        return Ok(());
    }
    r = FS_Read(buf.data as *mut c_void, buf.cursize, client!().clc.demofile)?;
    if r != buf.cursize {
        com_printf!(c!("Demo file was truncated.\n"));
        CL_DemoCompleted()?;
        return Ok(());
    }

    client!().clc.lastPacketTime = client!().cls.realtime;
    buf.readcount = 0;
    CL_ParseServerMessage(&mut buf)?;
    Ok(())
}

/// demo_protocols[i] (qcommon's zero-terminated list)
#[inline]
unsafe fn demo_protocol(i: usize) -> c_int {
    *demo_protocols.as_ptr().add(i)
}

/*
====================
CL_WalkDemoExt
====================
*/
pub unsafe fn CL_WalkDemoExt(arg: *mut c_char, name: *mut c_char, demofile: *mut c_int) -> ComResult<()> {
    let mut i = 0;
    *demofile = 0;
    while demo_protocol(i) != 0 {
        com_sprintf!(name, MAX_OSPATH, c!("demos/%s.dm_%d"), arg, demo_protocol(i));
        FS_FOpenFileRead(name, demofile, QTRUE)?;
        if *demofile != 0 {
            com_printf!(c!("Demo file: %s\n"), name);
            break;
        } else {
            com_printf!(c!("Not found: %s\n"), name);
        }
        i += 1;
    }
    Ok(())
}

/*
====================
CL_PlayDemo_f

demo <demoname>

====================
*/
pub unsafe fn CL_PlayDemo_f() -> ComResult<()> {
    let mut name = [0 as c_char; MAX_OSPATH as usize];
    let mut retry = [0 as c_char; MAX_OSPATH as usize];

    if Cmd_Argc() != 2 {
        com_printf!(c!("playdemo <demoname>\n"));
        return Ok(());
    }

    // make sure a local server is killed
    Cvar_Set(c!("sv_killserver"), c!("1"))?;

    CL_Disconnect(QTRUE)?;

    // open the demo file
    let arg = Cmd_Argv(1);

    // check for an extension .dm_?? (?? is protocol)
    let ext_test = arg.wrapping_add(strlen(arg)).wrapping_sub(6);
    if strlen(arg) > 6
        && *ext_test == b'.' as c_char
        && (*ext_test.add(1) == b'd' as c_char || *ext_test.add(1) == b'D' as c_char)
        && (*ext_test.add(2) == b'm' as c_char || *ext_test.add(2) == b'M' as c_char)
        && *ext_test.add(3) == b'_' as c_char
    {
        let protocol = atoi(ext_test.add(4));
        let mut i = 0;
        while demo_protocol(i) != 0 {
            if demo_protocol(i) == protocol {
                break;
            }
            i += 1;
        }
        if demo_protocol(i) != 0 {
            com_sprintf!(name.as_mut_ptr(), size_of::<[c_char; MAX_OSPATH as usize]>() as c_int, c!("demos/%s"), arg,);
            FS_FOpenFileRead(name.as_ptr(), &mut client!().clc.demofile, QTRUE)?;
        } else {
            com_printf!(c!("Protocol %d not supported for demos\n"), protocol);
            Q_strncpyz(retry.as_mut_ptr(), arg, size_of::<[c_char; MAX_OSPATH as usize]>() as c_int);
            let l = strlen(retry.as_ptr());
            retry[l - 6] = 0;
            CL_WalkDemoExt(retry.as_mut_ptr(), name.as_mut_ptr(), &mut client!().clc.demofile)?;
        }
    } else {
        CL_WalkDemoExt(arg, name.as_mut_ptr(), &mut client!().clc.demofile)?;
    }

    if client!().clc.demofile == 0 {
        return com_err!(ERR_DROP as c_int, c!("couldn't open %s"), name.as_ptr());
    }
    Q_strncpyz(client!().clc.demoName.as_mut_ptr(), Cmd_Argv(1), size_of::<[c_char; MAX_QPATH as usize]>() as c_int);

    Con_Close();

    client!().cls.state = CA_CONNECTED;
    client!().clc.demoplaying = qtrue;
    Q_strncpyz(client!().cls.servername.as_mut_ptr(), Cmd_Argv(1), size_of::<[c_char; MAX_OSPATH as usize]>() as c_int);

    // read demo messages until connected
    while client!().cls.state >= CA_CONNECTED && client!().cls.state < CA_PRIMED {
        CL_ReadDemoMessage()?;
    }
    // don't get the first snapshot this frame, to prevent the long
    // time from the gamestate load from messing causing a time skip
    client!().clc.firstDemoFrameSkipped = qfalse;
    Ok(())
}

/*
====================
CL_StartDemoLoop

Closing the main menu will restart the demo loop
====================
*/
pub unsafe fn CL_StartDemoLoop() {
    // start the demo loop again
    Cbuf_AddText(c!("d1\n"));
    client!().cls.keyCatchers = 0;
}

/*
==================
CL_NextDemo

Called when a demo or cinematic finishes
If the "nextdemo" cvar is set, that command will be issued
==================
*/
pub unsafe fn CL_NextDemo() -> ComResult<()> {
    let mut v = [0 as c_char; MAX_STRING_CHARS as usize];

    Q_strncpyz(
        v.as_mut_ptr(),
        Cvar_VariableString(c!("nextdemo")),
        size_of::<[c_char; MAX_STRING_CHARS as usize]>() as c_int,
    );
    v[MAX_STRING_CHARS as usize - 1] = 0;
    com_dprintf!(c!("CL_NextDemo: %s\n"), v.as_ptr());
    if v[0] == 0 {
        return Ok(());
    }

    Cvar_Set(c!("nextdemo"), c!(""))?;
    Cbuf_AddText(v.as_ptr());
    Cbuf_AddText(c!("\n"));
    Cbuf_Execute()?;
    Ok(())
}

//======================================================================

/*
=====================
CL_ShutdownAll
=====================
*/
pub unsafe fn CL_ShutdownAll() -> ComResult<()> {
    // clear sounds
    S_DisableSounds()?;
    // shutdown CGame
    CL_ShutdownCGame()?;
    // shutdown UI
    CL_ShutdownUI()?;

    // shutdown the renderer
    if let Some(re) = client!().re {
        re.Shutdown(qfalse); // don't destroy window or context
    }

    client!().cls.uiStarted = qfalse;
    client!().cls.cgameStarted = qfalse;
    client!().cls.rendererStarted = qfalse;
    client!().cls.soundRegistered = qfalse;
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
pub unsafe fn CL_FlushMemory() -> ComResult<()> {
    // shutdown all the client stuff
    CL_ShutdownAll()?;

    // if not running a server clear the whole hunk
    if com_sv_running.get().integer() == 0 {
        // clear the whole hunk
        Hunk_Clear()?;
        // clear collision map data
        CM_ClearMap();
    } else {
        // clear all the client data on the hunk
        Hunk_ClearToMark();
    }

    CL_StartHunkUsers()?;
    Ok(())
}

/*
=====================
CL_MapLoading

A local server is starting to load a map, so update the
screen to let the user know about it, then dump all client
memory on the hunk from cgame, ui, and renderer
=====================
*/
pub unsafe fn CL_MapLoading() -> ComResult<()> {
    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    Con_Close();
    client!().cls.keyCatchers = 0;

    // if we are already connected to the local host, stay connected
    if client!().cls.state >= CA_CONNECTED && Q_stricmp(client!().cls.servername.as_ptr(), c!("localhost")) == 0 {
        client!().cls.state = CA_CONNECTED; // so the connect screen is drawn
        Com_Memset(
            client!().cls.updateInfoString.as_mut_ptr() as *mut c_void,
            0,
            size_of::<[c_char; MAX_INFO_STRING as usize]>(),
        );
        Com_Memset(
            client!().clc.serverMessage.as_mut_ptr() as *mut c_void,
            0,
            size_of::<[c_char; MAX_STRING_TOKENS as usize]>(),
        );
        Com_Memset(addr_of_mut!(client!().cl.gameState) as *mut c_void, 0, size_of::<gameState_t>());
        client!().clc.lastPacketSentTime = -9999;
        SCR_UpdateScreen()?;
    } else {
        // clear nextmap so the cinematic shutdown doesn't execute it
        Cvar_Set(c!("nextmap"), c!(""))?;
        CL_Disconnect(QTRUE)?;
        Q_strncpyz(
            client!().cls.servername.as_mut_ptr(),
            c!("localhost"),
            size_of::<[c_char; MAX_OSPATH as usize]>() as c_int,
        );
        client!().cls.state = CA_CHALLENGING; // so the connect screen is drawn
        client!().cls.keyCatchers = 0;
        SCR_UpdateScreen()?;
        client!().clc.connectTime = -RETRANSMIT_TIMEOUT;
        NET_StringToAdr(client!().cls.servername.as_ptr(), &mut client!().clc.serverAddress);
        // we don't need a challenge on the localhost

        CL_CheckForResend()?;
    }
    Ok(())
}

/*
=====================
CL_ClearState

Called before parsing a gamestate
=====================
*/
pub unsafe fn CL_ClearState() {
    clear_state(CLIENT.get())
}

pub unsafe fn clear_state(ctx: &mut Client) {
    //	S_StopAllSounds();

    Com_Memset(addr_of_mut!(ctx.cl) as *mut c_void, 0, size_of::<clientActive_t>());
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
pub unsafe fn CL_Disconnect(showMainMenu: c_int) -> ComResult<()> {
    if com_cl_running.try_get().is_none() || com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    // shutting down the client so enter full screen ui mode
    Cvar_Set(c!("r_uiFullScreen"), c!("1"))?;

    if client!().clc.demorecording != 0 {
        CL_StopRecord_f()?;
    }

    if client!().clc.download != 0 {
        FS_FCloseFile(client!().clc.download)?;
        client!().clc.download = 0;
    }
    client!().clc.downloadName[0] = 0;
    client!().clc.downloadTempName[0] = 0;
    Cvar_Set(c!("cl_downloadName"), c!(""))?;

    if client!().clc.demofile != 0 {
        FS_FCloseFile(client!().clc.demofile)?;
        client!().clc.demofile = 0;
    }

    if !client!().uivm.is_null() && showMainMenu != 0 {
        crate::cl_ui::ui_set_active_menu(UIMENU_NONE)?;
    }

    SCR_StopCinematic()?;
    S_ClearSoundBuffer();

    // send a disconnect message to the server
    // send it a few times in case one is dropped
    if client!().cls.state >= CA_CONNECTED {
        CL_AddReliableCommand(c!("disconnect"))?;
        CL_WritePacket()?;
        CL_WritePacket()?;
        CL_WritePacket()?;
    }

    CL_ClearState();

    // wipe the client connection
    Com_Memset(addr_of_mut!(client!().clc) as *mut c_void, 0, size_of::<clientConnection_t>());

    client!().cls.state = CA_DISCONNECTED;

    // allow cheats locally
    Cvar_Set(c!("sv_cheats"), c!("1"))?;

    // not connected to a pure server anymore
    client!().cl_connectedToPureServer = 0;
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
pub unsafe fn CL_ForwardCommandToServer(string: *const c_char) -> ComResult<()> {
    let cmd = Cmd_Argv(0);

    // ignore key up commands
    if *cmd == b'-' as c_char {
        return Ok(());
    }

    if client!().clc.demoplaying != 0 || client!().cls.state < CA_CONNECTED || *cmd == b'+' as c_char {
        com_printf!(c!("Unknown command \"%s\"\n"), cmd);
        return Ok(());
    }

    if Cmd_Argc() > 1 {
        CL_AddReliableCommand(string)?;
    } else {
        CL_AddReliableCommand(cmd)?;
    }
    Ok(())
}

/*
===================
CL_RequestMotd

===================
*/
pub unsafe fn CL_RequestMotd() {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    if cl_motd.get().integer() == 0 {
        return;
    }
    com_printf!(c!("Resolving %s\n"), UPDATE_SERVER_NAME.as_ptr());
    if NET_StringToAdr(UPDATE_SERVER_NAME.as_ptr() as *const c_char, &mut client!().cls.updateServer) == 0 {
        com_printf!(c!("Couldn't resolve address\n"));
        return;
    }
    client!().cls.updateServer.port = BigShort(PORT_UPDATE as i16) as u16;
    com_printf!(
        c!("%s resolved to %i.%i.%i.%i:%i\n"),
        UPDATE_SERVER_NAME.as_ptr(),
        client!().cls.updateServer.ip[0] as c_int,
        client!().cls.updateServer.ip[1] as c_int,
        client!().cls.updateServer.ip[2] as c_int,
        client!().cls.updateServer.ip[3] as c_int,
        BigShort(client!().cls.updateServer.port as i16) as c_int,
    );

    info[0] = 0;
    // NOTE TTimo xoring against Com_Milliseconds, otherwise we may not have a true randomization
    // only srand I could catch before here is tr_noise.c l:26 srand(1001)
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=382
    // NOTE: the Com_Milliseconds xoring only affects the lower 16-bit word,
    //   but I decided it was enough randomization
    let r1 = rand();
    let r2 = rand();
    let ms = Com_Milliseconds();
    com_sprintf!(
        client!().cls.updateChallenge.as_mut_ptr(),
        size_of::<[c_char; MAX_TOKEN_CHARS as usize]>() as c_int,
        c!("%i"),
        (r1.wrapping_shl(16) ^ r2) ^ ms,
    );

    Info_SetValueForKey(info.as_mut_ptr(), c!("challenge"), client!().cls.updateChallenge.as_ptr());
    Info_SetValueForKey(info.as_mut_ptr(), c!("renderer"), client!().cls.glconfig.renderer_string.as_ptr());
    Info_SetValueForKey(info.as_mut_ptr(), c!("version"), com_version.get().string_ptr());

    net_out_of_band_print!(NS_CLIENT, client!().cls.updateServer, c!("getmotd \"%s\"\n"), info.as_ptr());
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
pub unsafe fn CL_RequestAuthorization() -> ComResult<()> {
    let mut nums = [0 as c_char; 64];

    if client!().cls.authorizeServer.port == 0 {
        com_printf!(c!("Resolving %s\n"), AUTHORIZE_SERVER_NAME.as_ptr());
        if NET_StringToAdr(AUTHORIZE_SERVER_NAME.as_ptr() as *const c_char, &mut client!().cls.authorizeServer) == 0 {
            com_printf!(c!("Couldn't resolve address\n"));
            return Ok(());
        }

        client!().cls.authorizeServer.port = BigShort(PORT_AUTHORIZE as i16) as u16;
        com_printf!(
            c!("%s resolved to %i.%i.%i.%i:%i\n"),
            AUTHORIZE_SERVER_NAME.as_ptr(),
            client!().cls.authorizeServer.ip[0] as c_int,
            client!().cls.authorizeServer.ip[1] as c_int,
            client!().cls.authorizeServer.ip[2] as c_int,
            client!().cls.authorizeServer.ip[3] as c_int,
            BigShort(client!().cls.authorizeServer.port as i16) as c_int,
        );
    }
    if client!().cls.authorizeServer.type_ == NA_BAD {
        return Ok(());
    }

    if Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
        Q_strncpyz(nums.as_mut_ptr(), c!("demota"), size_of::<[c_char; 64]>() as c_int);
    } else {
        // only grab the alphanumeric values from the cdkey, to avoid any dashes or spaces
        let mut j = 0;
        let mut l = strlen(cl_cdkey());
        if l > 32 {
            l = 32;
        }
        for i in 0..l {
            let ch = *cl_cdkey().add(i);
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

    let fs = Cvar_Get(c!("cl_anonymous"), c!("0"), CVAR_INIT | CVAR_SYSTEMINFO)?;

    net_out_of_band_print!(
        NS_CLIENT,
        client!().cls.authorizeServer,
        va!(c!("getKeyAuthorize %i %s"), cv(fs).integer, nums.as_ptr()),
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
pub unsafe fn CL_ForwardToServer_f() -> ComResult<()> {
    if client!().cls.state != CA_ACTIVE || client!().clc.demoplaying != 0 {
        com_printf!(c!("Not connected to a server.\n"));
        return Ok(());
    }

    // don't forward the first argument
    if Cmd_Argc() > 1 {
        CL_AddReliableCommand(Cmd_Args())?;
    }
    Ok(())
}

/*
==================
CL_Setenv_f

Mostly for controlling voodoo environment variables
==================
*/
pub unsafe fn CL_Setenv_f() -> ComResult<()> {
    let argc = Cmd_Argc();

    if argc > 2 {
        let mut buffer = [0 as c_char; 1024];

        strcpy_bounded(buffer.as_mut_ptr(), Cmd_Argv(1), 1024);
        strcat_bounded(buffer.as_mut_ptr(), c!("="), 1024);

        for i in 2..argc {
            strcat_bounded(buffer.as_mut_ptr(), Cmd_Argv(i), 1024);
            strcat_bounded(buffer.as_mut_ptr(), c!(" "), 1024);
        }

        // putenv keeps the pointer: a copy that outlives this frame (see
        // the module doc)
        let copy = malloc(strlen(buffer.as_ptr()) + 1) as *mut c_char;
        strcpy(copy, buffer.as_ptr());
        putenv(copy);
    } else if argc == 2 {
        let env = getenv(Cmd_Argv(1));

        if !env.is_null() {
            com_printf!(c!("%s=%s\n"), Cmd_Argv(1), env);
        } else {
            com_printf!(c!("%s undefined\n"), Cmd_Argv(1), env);
        }
    }
    Ok(())
}

/*
==================
CL_Disconnect_f
==================
*/
pub unsafe fn CL_Disconnect_f() -> ComResult<()> {
    SCR_StopCinematic()?;
    Cvar_Set(c!("ui_singlePlayerActive"), c!("0"))?;
    if client!().cls.state != CA_DISCONNECTED && client!().cls.state != CA_CINEMATIC {
        return com_err!(ERR_DISCONNECT as c_int, c!("Disconnected from server"));
    }
    Ok(())
}

/*
================
CL_Reconnect_f

================
*/
pub unsafe fn CL_Reconnect_f() -> ComResult<()> {
    if strlen(client!().cls.servername.as_ptr()) == 0 || strcmp(client!().cls.servername.as_ptr(), c!("localhost")) == 0
    {
        com_printf!(c!("Can't reconnect to localhost.\n"));
        return Ok(());
    }
    Cvar_Set(c!("ui_singlePlayerActive"), c!("0"))?;
    Cbuf_AddText(va!(c!("connect %s\n"), client!().cls.servername.as_ptr()));
    Ok(())
}

/*
================
CL_Connect_f

================
*/
pub unsafe fn CL_Connect_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("usage: connect [server]\n"));
        return Ok(());
    }

    Cvar_Set(c!("ui_singlePlayerActive"), c!("0"))?;

    // fire a message off to the motd server
    CL_RequestMotd();

    // clear any previous "server full" type messages
    client!().clc.serverMessage[0] = 0;

    let server = Cmd_Argv(1);

    if com_sv_running.get().integer() != 0 && strcmp(server, c!("localhost")) == 0 {
        // if running a local server, kill it
        SV_Shutdown(crate::cs!("Server quit\n"))?;
    }

    // make sure a local server is killed
    Cvar_Set(c!("sv_killserver"), c!("1"))?;
    SV_Frame(0)?;

    CL_Disconnect(QTRUE)?;
    Con_Close();

    /* MrE: 2000-09-13: now called in CL_DownloadsComplete
    CL_FlushMemory( );
    */

    Q_strncpyz(client!().cls.servername.as_mut_ptr(), server, size_of::<[c_char; MAX_OSPATH as usize]>() as c_int);

    if NET_StringToAdr(client!().cls.servername.as_ptr(), &mut client!().clc.serverAddress) == 0 {
        com_printf!(c!("Bad server address\n"));
        client!().cls.state = CA_DISCONNECTED;
        return Ok(());
    }
    if client!().clc.serverAddress.port == 0 {
        client!().clc.serverAddress.port = BigShort(PORT_SERVER as i16) as u16;
    }
    com_printf!(
        c!("%s resolved to %i.%i.%i.%i:%i\n"),
        client!().cls.servername.as_ptr(),
        client!().clc.serverAddress.ip[0] as c_int,
        client!().clc.serverAddress.ip[1] as c_int,
        client!().clc.serverAddress.ip[2] as c_int,
        client!().clc.serverAddress.ip[3] as c_int,
        BigShort(client!().clc.serverAddress.port as i16) as c_int,
    );

    // if we aren't playing on a lan, we need to authenticate
    // with the cd key
    if NET_IsLocalAddress(client!().clc.serverAddress) != 0 {
        client!().cls.state = CA_CHALLENGING;
    } else {
        client!().cls.state = CA_CONNECTING;
    }

    client!().cls.keyCatchers = 0;
    client!().clc.connectTime = -99999; // CL_CheckForResend() will fire immediately
    client!().clc.connectPacketCount = 0;

    // server connection string
    Cvar_Set(c!("cl_currentServerAddress"), server)?;
    Ok(())
}

/*
=====================
CL_Rcon_f

  Send the rest of the command line over as
  an unconnected command.
=====================
*/
pub unsafe fn CL_Rcon_f() -> ComResult<()> {
    let mut message = [0 as c_char; 1024];
    // uninitialised in the C when rconAddress doesn't resolve
    let mut to: netadr_t = zeroed();

    if rcon_client_password.get().string_ptr().is_null() {
        com_printf!(c!("You must set 'rconpassword' before\nissuing an rcon command.\n"));
        return Ok(());
    }

    message[0] = -1;
    message[1] = -1;
    message[2] = -1;
    message[3] = -1;
    message[4] = 0;

    strcat_bounded(message.as_mut_ptr(), c!("rcon "), 1024);

    strcat_bounded(message.as_mut_ptr(), rcon_client_password.get().string_ptr(), 1024);
    strcat_bounded(message.as_mut_ptr(), c!(" "), 1024);

    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=543
    strcat_bounded(message.as_mut_ptr(), Cmd_Cmd().add(5), 1024);

    if client!().cls.state >= CA_CONNECTED {
        to = client!().clc.netchan.remoteAddress;
    } else {
        if rconAddress.get().string_eq(c"") {
            com_printf!(c!("You must either be connected,\nor set the 'rconAddress' cvar\nto issue rcon commands\n"));

            return Ok(());
        }
        NET_StringToAdr(rconAddress.get().string_ptr(), &mut to);
        if to.port == 0 {
            to.port = BigShort(PORT_SERVER as i16) as u16;
        }
    }

    NET_SendPacket(NS_CLIENT, strlen(message.as_ptr()) as c_int + 1, message.as_ptr() as *const c_void, to);
    Ok(())
}

/*
=================
CL_SendPureChecksums
=================
*/
pub unsafe fn CL_SendPureChecksums() -> ComResult<()> {
    let mut cMsg = [0 as c_char; MAX_INFO_VALUE as usize];
    let size = size_of::<[c_char; MAX_INFO_VALUE as usize]>() as c_int;

    // if we are pure we need to send back a command with our referenced pk3 checksums
    let pChecksums = FS_ReferencedPakPureChecksums();

    // "cp"
    // "Yf"
    com_sprintf!(cMsg.as_mut_ptr(), size, c!("Yf "));
    Q_strcat(cMsg.as_mut_ptr(), size, va!(c!("%d "), client!().cl.serverId));
    Q_strcat(cMsg.as_mut_ptr(), size, pChecksums);
    for c in cMsg.iter_mut().take(2) {
        *c = c.wrapping_add(10);
    }
    CL_AddReliableCommand(cMsg.as_ptr())?;
    Ok(())
}

/*
=================
CL_ResetPureClientAtServer
=================
*/
pub unsafe fn CL_ResetPureClientAtServer() -> ComResult<()> {
    CL_AddReliableCommand(va!(c!("vdr")))?;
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
pub unsafe fn CL_Vid_Restart_f() -> ComResult<()> {
    // don't let them loop during the restart
    S_StopAllSounds()?;
    // shutdown the UI
    CL_ShutdownUI()?;
    // shutdown the CGame
    CL_ShutdownCGame()?;
    // shutdown the renderer and clear the renderer interface
    CL_ShutdownRef();
    // client is no longer pure untill new checksums are sent
    CL_ResetPureClientAtServer()?;
    // clear pak references
    FS_ClearPakReferences(FS_UI_REF | FS_CGAME_REF);
    // reinitialize the filesystem if the game directory or checksum has changed
    FS_ConditionalRestart(client!().clc.checksumFeed)?;

    client!().cls.rendererStarted = qfalse;
    client!().cls.uiStarted = qfalse;
    client!().cls.cgameStarted = qfalse;
    client!().cls.soundRegistered = qfalse;

    // unpause so the cgame definately gets a snapshot and renders a frame
    Cvar_Set(c!("cl_paused"), c!("0"))?;

    // if not running a server clear the whole hunk
    if com_sv_running.get().integer() == 0 {
        // clear the whole hunk
        Hunk_Clear()?;
    } else {
        // clear all the client data on the hunk
        Hunk_ClearToMark();
    }

    // initialize the renderer interface
    CL_InitRef()?;

    // startup all the client stuff
    CL_StartHunkUsers()?;

    // start the cgame if connected
    if client!().cls.state > CA_CONNECTED && client!().cls.state != CA_CINEMATIC {
        client!().cls.cgameStarted = qtrue;
        CL_InitCGame()?;
        // send pure checksums
        CL_SendPureChecksums()?;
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
pub unsafe fn CL_Snd_Restart_f() -> ComResult<()> {
    S_Shutdown();
    S_Init()?;

    CL_Vid_Restart_f()?;
    Ok(())
}

/*
==================
CL_PK3List_f
==================
*/
pub unsafe fn CL_OpenedPK3List_f() -> ComResult<()> {
    com_printf!(c!("Opened PK3 Names: %s\n"), FS_LoadedPakNames());
    Ok(())
}

/*
==================
CL_PureList_f
==================
*/
pub unsafe fn CL_ReferencedPK3List_f() -> ComResult<()> {
    com_printf!(c!("Referenced PK3 Names: %s\n"), FS_ReferencedPakNames());
    Ok(())
}

/*
==================
CL_Configstrings_f
==================
*/
pub unsafe fn CL_Configstrings_f() -> ComResult<()> {
    if client!().cls.state != CA_ACTIVE {
        com_printf!(c!("Not connected to a server.\n"));
        return Ok(());
    }

    for i in 0..MAX_CONFIGSTRINGS {
        let ofs = client!().cl.gameState.stringOffsets[i as usize];
        if ofs == 0 {
            continue;
        }
        com_printf!(c!("%4i: %s\n"), i, client!().cl.gameState.stringData.as_ptr().offset(ofs as isize));
    }
    Ok(())
}

/*
==============
CL_Clientinfo_f
==============
*/
pub unsafe fn CL_Clientinfo_f() -> ComResult<()> {
    com_printf!(c!("--------- Client Information ---------\n"));
    com_printf!(c!("state: %i\n"), client!().cls.state as c_int);
    com_printf!(c!("Server: %s\n"), client!().cls.servername.as_ptr());
    com_printf!(c!("User info settings:\n"));
    Info_Print(Cvar_InfoString(CVAR_USERINFO));
    com_printf!(c!("--------------------------------------\n"));
    Ok(())
}

//====================================================================

/*
=================
CL_DownloadsComplete

Called when all downloading has been completed
=================
*/
pub unsafe fn CL_DownloadsComplete() -> ComResult<()> {
    // if we downloaded files we need to restart the file system
    if client!().clc.downloadRestart != 0 {
        client!().clc.downloadRestart = qfalse;

        FS_Restart(client!().clc.checksumFeed)?; // We possibly downloaded a pak, restart the file system to load it

        // inform the server so we get new gamestate info
        CL_AddReliableCommand(c!("donedl"))?;

        // by sending the donedl command we request a new gamestate
        // so we don't want to load stuff yet
        return Ok(());
    }

    // let the client game init and load data
    client!().cls.state = CA_LOADING;

    // Pump the loop, this may change gamestate!
    Com_EventLoop()?;

    // if the gamestate was changed by calling Com_EventLoop
    // then we loaded everything already and we don't want to do it again.
    if client!().cls.state != CA_LOADING {
        return Ok(());
    }

    // starting to load a map so we get out of full screen ui mode
    Cvar_Set(c!("r_uiFullScreen"), c!("0"))?;

    // flush client memory and start loading stuff
    // this will also (re)load the UI
    // if this is a local client then only the client part of the hunk
    // will be cleared, note that this is done after the hunk mark has been set
    CL_FlushMemory()?;

    // initialize the CGame
    client!().cls.cgameStarted = qtrue;
    CL_InitCGame()?;

    // set pure checksums
    CL_SendPureChecksums()?;

    CL_WritePacket()?;
    CL_WritePacket()?;
    CL_WritePacket()?;
    Ok(())
}

/*
=================
CL_BeginDownload

Requests a file to download from the server.  Stores it in the current
game directory.
=================
*/
pub unsafe fn CL_BeginDownload(localName: *const c_char, remoteName: *const c_char) -> ComResult<()> {
    com_dprintf!(
        c!("***** CL_BeginDownload *****\nLocalname: %s\nRemotename: %s\n****************************\n"),
        localName,
        remoteName,
    );

    Q_strncpyz(client!().clc.downloadName.as_mut_ptr(), localName, size_of::<[c_char; MAX_OSPATH as usize]>() as c_int);
    com_sprintf!(
        client!().clc.downloadTempName.as_mut_ptr(),
        size_of::<[c_char; MAX_OSPATH as usize]>() as c_int,
        c!("%s.tmp"),
        localName,
    );

    // Set so UI gets access to it
    Cvar_Set(c!("cl_downloadName"), remoteName)?;
    Cvar_Set(c!("cl_downloadSize"), c!("0"))?;
    Cvar_Set(c!("cl_downloadCount"), c!("0"))?;
    Cvar_SetValue(c!("cl_downloadTime"), client!().cls.realtime as f32)?;

    client!().clc.downloadBlock = 0; // Starting new file
    client!().clc.downloadCount = 0;

    CL_AddReliableCommand(va!(c!("download %s"), remoteName))?;
    Ok(())
}

/*
=================
CL_NextDownload

A download completed or failed
=================
*/
pub unsafe fn CL_NextDownload() -> ComResult<()> {
    // We are looking to start a download here
    if client!().clc.downloadList[0] != 0 {
        let mut s = client!().clc.downloadList.as_mut_ptr();

        // format is:
        //  @remotename@localname@remotename@localname, etc.

        if *s == b'@' as c_char {
            s = s.add(1);
        }
        let remoteName = s;

        s = strchr(s, b'@' as c_int);
        if s.is_null() {
            CL_DownloadsComplete()?;
            return Ok(());
        }

        *s = 0;
        s = s.add(1);
        let localName = s;
        s = strchr(s, b'@' as c_int);
        if !s.is_null() {
            *s = 0;
            s = s.add(1);
        } else {
            s = localName.add(strlen(localName)); // point at the nul byte
        }

        CL_BeginDownload(localName, remoteName)?;

        client!().clc.downloadRestart = qtrue;

        // move over the rest
        memmove(client!().clc.downloadList.as_mut_ptr() as *mut c_void, s as *const c_void, strlen(s) + 1);

        return Ok(());
    }

    CL_DownloadsComplete()?;
    Ok(())
}

/*
=================
CL_InitDownloads

After receiving a valid game state, we valid the cgame and local zip files here
and determine if we need to download them
=================
*/
pub unsafe fn CL_InitDownloads() -> ComResult<()> {
    let mut missingfiles = [0 as c_char; 1024];

    if cl_allowDownload.get().integer() == 0 {
        // autodownload is disabled on the client
        // but it's possible that some referenced files on the server are missing
        if FS_ComparePaks(missingfiles.as_mut_ptr(), size_of::<[c_char; 1024]>() as c_int, QFALSE) != 0 {
            // NOTE TTimo I would rather have that printed as a modal message box
            //   but at this point while joining the game we don't know wether we will successfully join or not
            com_printf!(
                c!("\nWARNING: You are missing some files referenced by the server:\n%sYou might not be able to join the game\nGo to the setting menu to turn on autodownload, or get the file elsewhere\n\n"),
                missingfiles.as_ptr(),
            );
        }
    } else if FS_ComparePaks(
        client!().clc.downloadList.as_mut_ptr(),
        size_of::<[c_char; MAX_INFO_STRING as usize]>() as c_int,
        QTRUE,
    ) != 0
    {
        com_printf!(c!("Need paks: %s\n"), client!().clc.downloadList.as_ptr());

        if client!().clc.downloadList[0] != 0 {
            // if autodownloading is not enabled on the server
            client!().cls.state = CA_CONNECTED;
            CL_NextDownload()?;
            return Ok(());
        }
    }

    CL_DownloadsComplete()?;
    Ok(())
}

/*
=================
CL_CheckForResend

Resend a connect message if the last one has timed out
=================
*/
pub unsafe fn CL_CheckForResend() -> ComResult<()> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut data = [0 as c_char; MAX_INFO_STRING as usize];

    // don't send anything if playing back a demo
    if client!().clc.demoplaying != 0 {
        return Ok(());
    }

    // resend if we haven't gotten a reply yet
    if client!().cls.state != CA_CONNECTING && client!().cls.state != CA_CHALLENGING {
        return Ok(());
    }

    if client!().cls.realtime.wrapping_sub(client!().clc.connectTime) < RETRANSMIT_TIMEOUT {
        return Ok(());
    }

    client!().clc.connectTime = client!().cls.realtime; // for retransmit requests
    client!().clc.connectPacketCount = client!().clc.connectPacketCount.wrapping_add(1);

    match client!().cls.state {
        CA_CONNECTING => {
            // requesting a challenge
            if Sys_IsLANAddress(client!().clc.serverAddress) == 0 {
                CL_RequestAuthorization()?;
            }
            net_out_of_band_print!(NS_CLIENT, client!().clc.serverAddress, c!("getchallenge"));
        }

        CA_CHALLENGING => {
            // sending back the challenge
            let port = c_ftoi(Cvar_VariableValue(c!("net_qport")));

            Q_strncpyz(
                info.as_mut_ptr(),
                Cvar_InfoString(CVAR_USERINFO),
                size_of::<[c_char; MAX_INFO_STRING as usize]>() as c_int,
            );
            Info_SetValueForKey(info.as_mut_ptr(), c!("protocol"), va!(c!("%i"), PROTOCOL_VERSION));
            Info_SetValueForKey(info.as_mut_ptr(), c!("qport"), va!(c!("%i"), port));
            Info_SetValueForKey(info.as_mut_ptr(), c!("challenge"), va!(c!("%i"), client!().clc.challenge));

            strcpy(data.as_mut_ptr(), c!("connect "));
            // TTimo adding " " around the userinfo string to avoid truncated userinfo on the server
            //   (Com_TokenizeString tokenizes around spaces)
            data[8] = b'"' as c_char;

            // the C writes past data for a longer userinfo (see the module doc)
            let mut n = strlen(info.as_ptr());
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
            NET_OutOfBandData(NS_CLIENT, client!().clc.serverAddress, data.as_mut_ptr() as *mut u8, i as c_int + 10);
            // the most current userinfo has been sent, so watch for any
            // newer changes to userinfo variables
            cvar_modifiedFlags.fetch_and(!CVAR_USERINFO, Relaxed);
        }

        _ => return com_err!(ERR_FATAL as c_int, c!("CL_CheckForResend: bad cls.state")),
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
pub unsafe fn CL_DisconnectPacket(from: netadr_t) -> ComResult<()> {
    if client!().cls.state < CA_AUTHORIZING {
        return Ok(());
    }

    // if not from our server, ignore it
    if NET_CompareAdr(from, client!().clc.netchan.remoteAddress) == 0 {
        return Ok(());
    }

    // if we have received packets within three seconds, ignore it
    // (it might be a malicious spoof)
    if client!().cls.realtime.wrapping_sub(client!().clc.lastPacketTime) < 3000 {
        return Ok(());
    }

    // drop the connection
    com_printf!(c!("Server disconnected for unknown reason\n"));
    Cvar_Set(c!("com_errorMessage"), c!("Server disconnected for unknown reason\n"))?;
    CL_Disconnect(QTRUE)?;
    Ok(())
}

/*
===================
CL_MotdPacket

===================
*/
pub unsafe fn CL_MotdPacket(from: netadr_t) -> ComResult<()> {
    // if not from our server, ignore it
    if NET_CompareAdr(from, client!().cls.updateServer) == 0 {
        return Ok(());
    }

    let info = Cmd_Argv(1);

    // check challenge
    let mut challenge = Info_ValueForKey(info, c!("challenge"));
    if strcmp(challenge, client!().cls.updateChallenge.as_ptr()) != 0 {
        return Ok(());
    }

    challenge = Info_ValueForKey(info, c!("motd"));

    Q_strncpyz(
        client!().cls.updateInfoString.as_mut_ptr(),
        info,
        size_of::<[c_char; MAX_INFO_STRING as usize]>() as c_int,
    );
    Cvar_Set(c!("cl_motdString"), challenge)?;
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
pub unsafe fn CL_ServersResponsePacket(_from: netadr_t, msg: &mut msg_t) {
    let mut addresses = [serverAddress_t::default(); MAX_SERVERSPERPACKET];
    let total: c_int;

    com_printf!(c!("CL_ServersResponsePacket\n"));

    if client!().cls.numglobalservers == -1 {
        // state to detect lack of servers or lack of response
        client!().cls.numglobalservers = 0;
        client!().cls.numGlobalServerAddresses = 0;
    }

    if client!().cls.nummplayerservers == -1 {
        client!().cls.nummplayerservers = 0;
    }

    // parse through server response string
    let mut numservers = 0usize;
    // buffptr and buffend as offsets into msg->data; a byte past the
    // buffer reads as 0 (see the module doc)
    let data = (*msg).data;
    let maxsize = (*msg).maxsize as isize;
    let byte_at = |k: isize| -> u8 {
        if k >= 0 && k < maxsize {
            *data.offset(k)
        } else {
            0
        }
    };
    let mut buffptr: isize = 0;
    let buffend: isize = (*msg).cursize as isize;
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
            c!("server: %d ip: %d.%d.%d.%d:%d\n"),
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
    if client!().cls.masterNum == 0 {
        count = client!().cls.numglobalservers;
        max = MAX_GLOBAL_SERVERS;
    } else {
        count = client!().cls.nummplayerservers;
        max = MAX_OTHER_SERVERS;
    }

    let mut i = 0usize;
    while i < numservers && count < max {
        // a negative count indexes before the array (see the module doc)
        if count < 0 {
            break;
        }
        // build net address
        let server: *mut serverInfo_t = if client!().cls.masterNum == 0 {
            &mut client!().cls.globalServers[count as usize]
        } else {
            &mut client!().cls.mplayerServers[count as usize]
        };

        CL_InitServerInfo(&mut *server, &addresses[i]);
        // advance to next slot
        count += 1;
        i += 1;
    }

    // if getting the global list
    if client!().cls.masterNum == 0 && client!().cls.numGlobalServerAddresses < MAX_GLOBAL_SERVERS {
        // if we couldn't store the servers in the main list anymore
        while i < numservers && count >= max {
            // the C checks the bound only before the loop (see the module doc)
            if !(0..MAX_GLOBAL_SERVERS).contains(&client!().cls.numGlobalServerAddresses) {
                break;
            }
            // just store the addresses in an additional list
            let addr = &mut client!().cls.globalServerAddresses[client!().cls.numGlobalServerAddresses as usize];
            client!().cls.numGlobalServerAddresses += 1;
            addr.ip[0] = addresses[i].ip[0];
            addr.ip[1] = addresses[i].ip[1];
            addr.ip[2] = addresses[i].ip[2];
            addr.ip[3] = addresses[i].ip[3];
            addr.port = addresses[i].port;
            i += 1;
        }
    }

    if client!().cls.masterNum == 0 {
        client!().cls.numglobalservers = count;
        total = count.wrapping_add(client!().cls.numGlobalServerAddresses);
    } else {
        client!().cls.nummplayerservers = count;
        total = count;
    }

    com_printf!(c!("%d servers parsed (total %d)\n"), numservers as c_int, total);
}

/*
=================
CL_ConnectionlessPacket

Responses to broadcasts, etc
=================
*/
pub unsafe fn CL_ConnectionlessPacket(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg)?; // skip the -1

    let mut s = MSG_ReadStringLine(msg)?;

    Cmd_TokenizeString(s);

    let c = Cmd_Argv(0);

    com_dprintf!(c!("CL packet %s: %s\n"), NET_AdrToString(from), c);

    // challenge from the server we are connecting to
    if Q_stricmp(c, c!("challengeResponse")) == 0 {
        if client!().cls.state != CA_CONNECTING {
            com_printf!(c!("Unwanted challenge response received.  Ignored.\n"));
        } else {
            // start sending challenge repsonse instead of challenge request packets
            client!().clc.challenge = atoi(Cmd_Argv(1));
            client!().cls.state = CA_CHALLENGING;
            client!().clc.connectPacketCount = 0;
            client!().clc.connectTime = -99999;

            // take this address as the new server address.  This allows
            // a server proxy to hand off connections to multiple servers
            client!().clc.serverAddress = from;
            com_dprintf!(c!("challengeResponse: %d\n"), client!().clc.challenge);
        }
        return Ok(());
    }

    // server connection
    if Q_stricmp(c, c!("connectResponse")) == 0 {
        if client!().cls.state >= CA_CONNECTED {
            com_printf!(c!("Dup connect received.  Ignored.\n"));
            return Ok(());
        }
        if client!().cls.state != CA_CHALLENGING {
            com_printf!(c!("connectResponse packet while not connecting.  Ignored.\n"));
            return Ok(());
        }
        if NET_CompareBaseAdr(from, client!().clc.serverAddress) == 0 {
            com_printf!(c!("connectResponse from a different address.  Ignored.\n"));
            // both point at NET_AdrToString's one static buffer: gcc
            // evaluates the arguments right to left (see the module doc)
            let should = NET_AdrToString(client!().clc.serverAddress);
            let got = NET_AdrToString(from);
            com_printf!(c!("%s should have been %s\n"), got, should);
            return Ok(());
        }
        Netchan_Setup(NS_CLIENT, &mut client!().clc.netchan, from, c_ftoi(Cvar_VariableValue(c!("net_qport"))));
        client!().cls.state = CA_CONNECTED;
        client!().clc.lastPacketSentTime = -9999; // send first packet immediately
        return Ok(());
    }

    // server responding to an info broadcast
    if Q_stricmp(c, c!("infoResponse")) == 0 {
        CL_ServerInfoPacket(from, msg)?;
        return Ok(());
    }

    // server responding to a get playerlist
    if Q_stricmp(c, c!("statusResponse")) == 0 {
        CL_ServerStatusResponse(from, msg)?;
        return Ok(());
    }

    // a disconnect message from the server, which will happen if the server
    // dropped the connection but it is still getting packets from us
    if Q_stricmp(c, c!("disconnect")) == 0 {
        CL_DisconnectPacket(from)?;
        return Ok(());
    }

    // echo request from server
    if Q_stricmp(c, c!("echo")) == 0 {
        net_out_of_band_print!(NS_CLIENT, from, c!("%s"), Cmd_Argv(1));
        return Ok(());
    }

    // cd check
    if Q_stricmp(c, c!("keyAuthorize")) == 0 {
        // we don't use these now, so dump them on the floor
        return Ok(());
    }

    // global MOTD from id
    if Q_stricmp(c, c!("motd")) == 0 {
        CL_MotdPacket(from)?;
        return Ok(());
    }

    // echo request from server
    if Q_stricmp(c, c!("print")) == 0 {
        s = MSG_ReadString(msg)?;
        Q_strncpyz(
            client!().clc.serverMessage.as_mut_ptr(),
            s,
            size_of::<[c_char; MAX_STRING_TOKENS as usize]>() as c_int,
        );
        com_printf!(c!("%s"), s);
        return Ok(());
    }

    // echo request from server
    if Q_strncmp(c, c!("getserversResponse"), 18) == 0 {
        CL_ServersResponsePacket(from, msg);
        return Ok(());
    }

    com_dprintf!(c!("Unknown connectionless packet command.\n"));
    Ok(())
}

/*
=================
CL_PacketEvent

A packet has arrived from the main event loop
=================
*/
pub unsafe fn CL_PacketEvent(from: netadr_t, msg: *mut msg_t) -> ComResult<()> {
    let msg = &mut *msg;
    client!().clc.lastPacketTime = client!().cls.realtime;

    if (*msg).cursize >= 4 && ((*msg).data as *const c_int).read_unaligned() == -1 {
        CL_ConnectionlessPacket(from, msg)?;
        return Ok(());
    }

    if client!().cls.state < CA_CONNECTED {
        return Ok(()); // can't be a valid sequenced packet
    }

    if (*msg).cursize < 4 {
        com_printf!(c!("%s: Runt packet\n"), NET_AdrToString(from));
        return Ok(());
    }

    //
    // packet from server
    //
    if NET_CompareAdr(from, client!().clc.netchan.remoteAddress) == 0 {
        com_dprintf!(c!("%s:sequenced packet without connection\n"), NET_AdrToString(from));
        // FIXME: send a client disconnect?
        return Ok(());
    }

    if CL_Netchan_Process(&mut client!().clc.netchan, msg)? == 0 {
        return Ok(()); // out of order, duplicated, etc
    }

    // the header is different lengths for reliable and unreliable messages
    let headerBytes = (*msg).readcount;

    // track the last message received so it can be returned in
    // client messages, allowing the server to detect a dropped
    // gamestate
    client!().clc.serverMessageSequence = LittleLong(((*msg).data as *const c_int).read_unaligned());

    client!().clc.lastPacketTime = client!().cls.realtime;
    CL_ParseServerMessage(msg)?;

    //
    // we don't know if it is ok to save a demo message until
    // after we have parsed the frame
    //
    if client!().clc.demorecording != 0 && client!().clc.demowaiting == 0 {
        CL_WriteDemoMessage(msg, headerBytes)?;
    }
    Ok(())
}

/*
==================
CL_CheckTimeout

==================
*/
pub unsafe fn CL_CheckTimeout() -> ComResult<()> {
    //
    // check timeout
    //
    if (cl_paused.get().integer() == 0 || sv_paused.get().integer() == 0)
        && client!().cls.state >= CA_CONNECTED
        && client!().cls.state != CA_CINEMATIC
        && client!().cls.realtime.wrapping_sub(client!().clc.lastPacketTime) as f32 > cl_timeout.get().value() * 1000.0
    {
        client!().cl.timeoutcount = client!().cl.timeoutcount.wrapping_add(1);
        if client!().cl.timeoutcount > 5 {
            // timeoutcount saves debugger
            com_printf!(c!("\nServer connection timed out.\n"));
            CL_Disconnect(QTRUE)?;
        }
    } else {
        client!().cl.timeoutcount = 0;
    }
    Ok(())
}

//============================================================================

/*
==================
CL_CheckUserinfo

==================
*/
pub unsafe fn CL_CheckUserinfo() -> ComResult<()> {
    // don't add reliable commands when not yet connected
    if client!().cls.state < CA_CHALLENGING {
        return Ok(());
    }
    // don't overflow the reliable command buffer when paused
    if cl_paused.get().integer() != 0 {
        return Ok(());
    }
    // send a reliable userinfo update if needed
    if cvar_modifiedFlags.load(Relaxed) & CVAR_USERINFO != 0 {
        cvar_modifiedFlags.fetch_and(!CVAR_USERINFO, Relaxed);
        CL_AddReliableCommand(va!(c!("userinfo \"%s\""), Cvar_InfoString(CVAR_USERINFO)))?;
    }
    Ok(())
}

/*
==================
CL_Frame

==================
*/
pub unsafe fn CL_Frame(mut msec: c_int) -> ComResult<()> {
    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    if client!().cls.state == CA_DISCONNECTED
        && (client!().cls.keyCatchers & KEYCATCH_UI) == 0
        && com_sv_running.get().integer() == 0
    {
        // if disconnected, bring up the menu
        S_StopAllSounds()?;
        crate::cl_ui::ui_set_active_menu(UIMENU_MAIN)?;
    }

    // if recording an avi, lock to a fixed fps
    if cl_avidemo.get().integer() != 0 && msec != 0 {
        // save the current screen
        if client!().cls.state == CA_ACTIVE || cl_forceavidemo.get().integer() != 0 {
            Cbuf_ExecuteText(EXEC_NOW as c_int, c!("screenshot silent\n"));
        }
        // fixed time for next frame'
        msec = c_ftoi((1000 / cl_avidemo.get().integer()) as f32 * com_timescale.get().value());
        if msec == 0 {
            msec = 1;
        }
    }

    // save the msec before checking pause
    client!().cls.realFrametime = msec;

    // decide the simulation time
    client!().cls.frametime = msec;

    client!().cls.realtime = client!().cls.realtime.wrapping_add(client!().cls.frametime);

    if cl_timegraph.get().integer() != 0 {
        SCR_DebugGraph((client!().cls.realFrametime as f64 * 0.25) as f32, 0);
    }

    // see if we need to update any userinfo
    CL_CheckUserinfo()?;

    // if we haven't gotten a packet in a long time,
    // drop the connection
    CL_CheckTimeout()?;

    // send intentions now
    CL_SendCmd()?;

    // resend a connection request if necessary
    CL_CheckForResend()?;

    // decide on the serverTime to render
    CL_SetCGameTime()?;

    // update the screen
    SCR_UpdateScreen()?;

    // update audio
    S_Update()?;

    // advance local effects for next frame
    SCR_RunCinematic()?;

    Con_RunConsole();

    client!().cls.framecount = client!().cls.framecount.wrapping_add(1);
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
pub unsafe fn CL_RefPrint(print_level: c_int, msg: *const c_char) {
    if print_level == PRINT_ALL as c_int {
        com_printf!(c!("%s"), msg);
    } else if print_level == PRINT_WARNING as c_int {
        com_printf!(c!("^3%s"), msg); // yellow
    } else if print_level == PRINT_DEVELOPER as c_int {
        com_dprintf!(c!("^1%s"), msg); // red
    }
}

/*
============
CL_ShutdownRef
============
*/
pub unsafe fn CL_ShutdownRef() {
    shutdown_ref(CLIENT.get())
}

pub unsafe fn shutdown_ref(ctx: &mut Client) {
    if let Some(re) = ctx.re.take() {
        re.Shutdown(qtrue);
    }
}

/*
============
CL_InitRenderer
============
*/
pub unsafe fn CL_InitRenderer() {
    init_renderer(CLIENT.get())
}

pub unsafe fn init_renderer(ctx: &mut Client) {
    // this sets up the renderer and calls R_Init
    ctx.re.unwrap().BeginRegistration(&mut ctx.cls.glconfig);

    // load character sets
    ctx.cls.charSetShader = ctx.re.unwrap().RegisterShader(c"gfx/2d/bigchars");
    ctx.cls.whiteShader = ctx.re.unwrap().RegisterShader(c"white");
    ctx.cls.consoleShader = ctx.re.unwrap().RegisterShader(c"console");
    let width = ctx.cls.glconfig.vidWidth / SMALLCHAR_WIDTH - 2;
    CON.get().g_console_field_width = width;
    KEYS.get().g_consoleField.widthInChars = width;
}

/*
============================
CL_StartHunkUsers

After the server has cleared the hunk, these will need to be restarted
This is the only place that any of these functions are called from
============================
*/
pub unsafe fn CL_StartHunkUsers() -> ComResult<()> {
    if com_cl_running.try_get().is_none() {
        return Ok(());
    }

    if com_cl_running.get().integer() == 0 {
        return Ok(());
    }

    if client!().cls.rendererStarted == 0 {
        client!().cls.rendererStarted = qtrue;
        CL_InitRenderer();
    }

    if client!().cls.soundStarted == 0 {
        client!().cls.soundStarted = qtrue;
        S_Init()?;
    }

    if client!().cls.soundRegistered == 0 {
        client!().cls.soundRegistered = qtrue;
        S_BeginRegistration()?;
    }

    if client!().cls.uiStarted == 0 {
        client!().cls.uiStarted = qtrue;
        CL_InitUI()?;
    }
    Ok(())
}

/*
============
CL_RefMalloc
============
*/
pub unsafe fn CL_RefMalloc(size: c_int) -> *mut c_void {
    Z_TagMalloc(size, TAG_RENDERER as c_int).or_raise()
}

pub unsafe fn CL_ScaledMilliseconds() -> c_int {
    c_ftoi(Sys_Milliseconds() as f32 * com_timescale.get().value())
}

/// ri.Error: Com_Error, the message formatted by the renderer into a
/// MAXPRINTMSG buffer (ri_error!), as Com_Error's vsnprintf did
unsafe fn CL_RefError(level: c_int, msg: *const c_char) {
    com_error!(level, c!("%s"), msg)
}

/// The engine functions the renderer calls (CL_InitRef's refimport_t)
struct ClientRefImport;

static CLIENT_REF_IMPORT: &dyn RefImport = &ClientRefImport;

impl RefImport for ClientRefImport {
    fn Cmd_AddCommand(&self, name: &CStr, cmd: Option<unsafe fn()>) {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { Cmd_AddCommand(name.as_ptr(), cmd) }
    }
    fn Cmd_RemoveCommand(&self, name: &CStr) {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { Cmd_RemoveCommand(name.as_ptr()) }
    }
    fn Cmd_Argc(&self) -> c_int {
        Cmd_Argc()
    }
    fn Cmd_Argv(&self, i: c_int) -> *mut c_char {
        Cmd_Argv(i)
    }
    fn Printf(&self, printLevel: c_int, msg: &CStr) {
        // SAFETY: msg is a valid NUL-terminated string
        unsafe { CL_RefPrint(printLevel, msg.as_ptr()) }
    }
    fn Error(&self, errorLevel: c_int, msg: &CStr) {
        // SAFETY: msg is a valid NUL-terminated string
        unsafe { CL_RefError(errorLevel, msg.as_ptr()) }
    }
    fn Milliseconds(&self) -> c_int {
        // SAFETY: main thread only
        unsafe { CL_ScaledMilliseconds() }
    }
    fn Malloc(&self, bytes: c_int) -> *mut c_void {
        // SAFETY: main thread only, as the zone
        unsafe { CL_RefMalloc(bytes) }
    }
    fn Free(&self, buf: *mut c_void) {
        // SAFETY: buf came from Malloc
        unsafe { Z_Free(buf) }
    }
    fn Hunk_Alloc(&self, size: c_int, pref: ha_pref) -> *mut c_void {
        // SAFETY: main thread only, as the hunk
        unsafe { qcommon::raising::hunk_alloc(size, pref) }
    }
    fn CM_DrawDebugSurface(&self, drawPoly: Option<unsafe fn(color: c_int, numPoints: c_int, points: *mut f32)>) {
        // SAFETY: main thread only
        unsafe { qcommon::raising::cm_draw_debug_surface(drawPoly) }
    }
    fn FS_ReadFile(&self, name: &CStr, buf: *mut *mut c_void) -> c_int {
        // SAFETY: name is NUL-terminated; buf is null or a valid out pointer (caller's contract)
        unsafe { qcommon::raising::fs_read_file(name.as_ptr(), buf) }
    }
    fn FS_FreeFile(&self, buf: *mut c_void) {
        // SAFETY: buf came from FS_ReadFile
        unsafe { qcommon::raising::fs_free_file(buf) }
    }
    fn FS_WriteFile(&self, qpath: &CStr, buffer: &[u8]) {
        // SAFETY: the slice gives the pointer and the size together
        unsafe { qcommon::raising::fs_write_file(qpath.as_ptr(), buffer.as_ptr() as *const c_void, buffer.len() as c_int) }
    }
    fn FS_FreeFileList(&self, filelist: *mut *mut c_char) {
        // SAFETY: filelist came from FS_ListFiles
        unsafe { qcommon::raising::fs_free_file_list(filelist) }
    }
    fn FS_ListFiles(&self, name: &CStr, extension: &CStr, numfilesfound: &mut c_int) -> *mut *mut c_char {
        // SAFETY: NUL-terminated strings and a valid out pointer
        unsafe { qcommon::raising::fs_list_files(name.as_ptr(), extension.as_ptr(), numfilesfound) }
    }
    fn FS_FileExists(&self, file: &CStr) -> qboolean {
        // SAFETY: file is a valid NUL-terminated string
        unsafe { FS_FileExists(file.as_ptr()) }
    }
    fn Cvar_Get(&self, name: &CStr, value: &CStr, flags: c_int) -> *mut cvar_t {
        // SAFETY: NUL-terminated strings
        unsafe { qcommon::raising::cvar_get(name.as_ptr(), value.as_ptr(), flags) }
    }
    fn Cvar_Set(&self, name: &CStr, value: Option<&CStr>) {
        // SAFETY: NUL-terminated name; value is null or NUL-terminated
        unsafe { qcommon::raising::cvar_set(name.as_ptr(), value.map_or(null(), |v| v.as_ptr())) }
    }
    fn CIN_UploadCinematic(&self, handle: c_int) {
        // SAFETY: main thread only
        unsafe { CIN_UploadCinematic(handle) }
    }
    fn CIN_PlayCinematic(&self, arg0: &CStr, xpos: c_int, ypos: c_int, width: c_int, height: c_int, bits: c_int) -> c_int {
        // SAFETY: arg0 is a valid NUL-terminated string
        unsafe { crate::cl_cin::CIN_PlayCinematic_ri(arg0.as_ptr(), xpos, ypos, width, height, bits) }
    }
    fn CIN_RunCinematic(&self, handle: c_int) -> e_status {
        // SAFETY: main thread only
        unsafe { crate::cl_cin::CIN_RunCinematic_ri(handle) }
    }
}

/*
============
CL_InitRef
============
*/
pub unsafe fn CL_InitRef() -> ComResult<()> {
    com_printf!(c!("----- Initializing Renderer ----\n"));

    let ret = GetRefAPI(REF_API_VERSION, &CLIENT_REF_IMPORT);

    com_printf!(c!("-------------------------------\n"));

    let Some(re) = ret else {
        return com_err!(ERR_FATAL as c_int, c!("Couldn't initialize refresh"));
    };
    client!().re = Some(re);

    // unpause so the cgame definately gets a snapshot and renders a frame
    Cvar_Set(c!("cl_paused"), c!("0"))?;
    Ok(())
}

//===========================================================================================

pub unsafe fn CL_SetModel_f() -> ComResult<()> {
    let mut name = [0 as c_char; 256];

    let arg = Cmd_Argv(1);
    if *arg != 0 {
        Cvar_Set(c!("model"), arg)?;
        Cvar_Set(c!("headmodel"), arg)?;
    } else {
        Cvar_VariableStringBuffer(c!("model"), name.as_mut_ptr(), size_of::<[c_char; 256]>() as c_int);
        com_printf!(c!("model is set to %s\n"), name.as_ptr());
    }
    Ok(())
}

/*
====================
CL_Init
====================
*/
pub unsafe fn CL_Init() -> ComResult<()> {
    com_printf!(c!("----- Client Initialization -----\n"));

    Con_Init()?;

    CL_ClearState();

    client!().cls.state = CA_DISCONNECTED; // no longer CA_UNINITIALIZED

    client!().cls.realtime = 0;

    CL_InitInput()?;

    //
    // register our variables
    //
    cl_noprint.set(CvarRef::from_ptr(Cvar_Get(c!("cl_noprint"), c!("0"), 0)?));
    cl_motd.set(CvarRef::from_ptr(Cvar_Get(c!("cl_motd"), c!("1"), 0)?));

    cl_timeout.set(CvarRef::from_ptr(Cvar_Get(c!("cl_timeout"), c!("200"), 0)?));

    cl_timeNudge.set(CvarRef::from_ptr(Cvar_Get(c!("cl_timeNudge"), c!("0"), CVAR_TEMP)?));
    cl_shownet.set(CvarRef::from_ptr(Cvar_Get(c!("cl_shownet"), c!("0"), CVAR_TEMP)?));
    cl_showSend.set(CvarRef::from_ptr(Cvar_Get(c!("cl_showSend"), c!("0"), CVAR_TEMP)?));
    cl_showTimeDelta.set(CvarRef::from_ptr(Cvar_Get(c!("cl_showTimeDelta"), c!("0"), CVAR_TEMP)?));
    cl_freezeDemo.set(CvarRef::from_ptr(Cvar_Get(c!("cl_freezeDemo"), c!("0"), CVAR_TEMP)?));
    rcon_client_password.set(CvarRef::from_ptr(Cvar_Get(c!("rconPassword"), c!(""), CVAR_TEMP)?));
    cl_activeAction.set(CvarRef::from_ptr(Cvar_Get(c!("activeAction"), c!(""), CVAR_TEMP)?));

    cl_timedemo.set(CvarRef::from_ptr(Cvar_Get(c!("timedemo"), c!("0"), 0)?));
    cl_avidemo.set(CvarRef::from_ptr(Cvar_Get(c!("cl_avidemo"), c!("0"), 0)?));
    cl_forceavidemo.set(CvarRef::from_ptr(Cvar_Get(c!("cl_forceavidemo"), c!("0"), 0)?));

    rconAddress.set(CvarRef::from_ptr(Cvar_Get(c!("rconAddress"), c!(""), 0)?));

    cl_yawspeed.set(CvarRef::from_ptr(Cvar_Get(c!("cl_yawspeed"), c!("140"), CVAR_ARCHIVE)?));
    cl_pitchspeed.set(CvarRef::from_ptr(Cvar_Get(c!("cl_pitchspeed"), c!("140"), CVAR_ARCHIVE)?));
    cl_anglespeedkey.set(CvarRef::from_ptr(Cvar_Get(c!("cl_anglespeedkey"), c!("1.5"), 0)?));

    cl_maxpackets.set(CvarRef::from_ptr(Cvar_Get(c!("cl_maxpackets"), c!("30"), CVAR_ARCHIVE)?));
    cl_packetdup.set(CvarRef::from_ptr(Cvar_Get(c!("cl_packetdup"), c!("1"), CVAR_ARCHIVE)?));

    cl_run.set(CvarRef::from_ptr(Cvar_Get(c!("cl_run"), c!("1"), CVAR_ARCHIVE)?));
    cl_sensitivity.set(CvarRef::from_ptr(Cvar_Get(c!("sensitivity"), c!("5"), CVAR_ARCHIVE)?));
    cl_mouseAccel.set(CvarRef::from_ptr(Cvar_Get(c!("cl_mouseAccel"), c!("0"), CVAR_ARCHIVE)?));
    cl_freelook.set(CvarRef::from_ptr(Cvar_Get(c!("cl_freelook"), c!("1"), CVAR_ARCHIVE)?));

    cl_showMouseRate.set(CvarRef::from_ptr(Cvar_Get(c!("cl_showmouserate"), c!("0"), 0)?));

    cl_allowDownload.set(CvarRef::from_ptr(Cvar_Get(c!("cl_allowDownload"), c!("0"), CVAR_ARCHIVE)?));

    cl_conXOffset.set(CvarRef::from_ptr(Cvar_Get(c!("cl_conXOffset"), c!("0"), 0)?));
    // (MACOS_X: r_inGameVideo "0")
    cl_inGameVideo.set(CvarRef::from_ptr(Cvar_Get(c!("r_inGameVideo"), c!("1"), CVAR_ARCHIVE)?));

    cl_serverStatusResendTime.set(CvarRef::from_ptr(Cvar_Get(c!("cl_serverStatusResendTime"), c!("750"), 0)?));

    // init autoswitch so the ui will have it correctly even
    // if the cgame hasn't been started
    Cvar_Get(c!("cg_autoswitch"), c!("1"), CVAR_ARCHIVE)?;

    m_pitch.set(CvarRef::from_ptr(Cvar_Get(c!("m_pitch"), c!("0.022"), CVAR_ARCHIVE)?));
    m_yaw.set(CvarRef::from_ptr(Cvar_Get(c!("m_yaw"), c!("0.022"), CVAR_ARCHIVE)?));
    m_forward.set(CvarRef::from_ptr(Cvar_Get(c!("m_forward"), c!("0.25"), CVAR_ARCHIVE)?));
    m_side.set(CvarRef::from_ptr(Cvar_Get(c!("m_side"), c!("0.25"), CVAR_ARCHIVE)?));
    // (MACOS_X: m_filter "1")
    m_filter.set(CvarRef::from_ptr(Cvar_Get(c!("m_filter"), c!("0"), CVAR_ARCHIVE)?));

    cl_motdString.set(CvarRef::from_ptr(Cvar_Get(c!("cl_motdString"), c!(""), CVAR_ROM)?));

    Cvar_Get(c!("cl_maxPing"), c!("800"), CVAR_ARCHIVE)?;

    // userinfo
    Cvar_Get(c!("name"), c!("UnnamedPlayer"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("rate"), c!("3000"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("snaps"), c!("20"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("model"), c!("sarge"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("headmodel"), c!("sarge"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("team_model"), c!("james"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("team_headmodel"), c!("*james"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("g_redTeam"), c!("Stroggs"), CVAR_SERVERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("g_blueTeam"), c!("Pagans"), CVAR_SERVERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("color1"), c!("4"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("color2"), c!("5"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("handicap"), c!("100"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("teamtask"), c!("0"), CVAR_USERINFO)?;
    Cvar_Get(c!("sex"), c!("male"), CVAR_USERINFO | CVAR_ARCHIVE)?;
    Cvar_Get(c!("cl_anonymous"), c!("0"), CVAR_USERINFO | CVAR_ARCHIVE)?;

    Cvar_Get(c!("password"), c!(""), CVAR_USERINFO)?;
    Cvar_Get(c!("cg_predictItems"), c!("1"), CVAR_USERINFO | CVAR_ARCHIVE)?;

    // cgame might not be initialized before menu is used
    Cvar_Get(c!("cg_viewsize"), c!("100"), CVAR_ARCHIVE)?;

    //
    // register our commands
    //
    cmd_add_command(c!("cmd"), Some(CL_ForwardToServer_f));
    cmd_add_command(c!("configstrings"), Some(CL_Configstrings_f));
    cmd_add_command(c!("clientinfo"), Some(CL_Clientinfo_f));
    cmd_add_command(c!("snd_restart"), Some(CL_Snd_Restart_f));
    cmd_add_command(c!("vid_restart"), Some(CL_Vid_Restart_f));
    cmd_add_command(c!("disconnect"), Some(CL_Disconnect_f));
    cmd_add_command(c!("record"), Some(CL_Record_f));
    cmd_add_command(c!("demo"), Some(CL_PlayDemo_f));
    cmd_add_command(c!("cinematic"), Some(CL_PlayCinematic_f));
    cmd_add_command(c!("stoprecord"), Some(CL_StopRecord_f));
    cmd_add_command(c!("connect"), Some(CL_Connect_f));
    cmd_add_command(c!("reconnect"), Some(CL_Reconnect_f));
    cmd_add_command(c!("localservers"), Some(CL_LocalServers_f));
    cmd_add_command(c!("globalservers"), Some(CL_GlobalServers_f));
    cmd_add_command(c!("rcon"), Some(CL_Rcon_f));
    cmd_add_command(c!("setenv"), Some(CL_Setenv_f));
    cmd_add_command(c!("ping"), Some(CL_Ping_f));
    cmd_add_command(c!("serverstatus"), Some(CL_ServerStatus_f));
    cmd_add_command(c!("showip"), Some(CL_ShowIP_f));
    cmd_add_command(c!("fs_openedList"), Some(CL_OpenedPK3List_f));
    cmd_add_command(c!("fs_referencedList"), Some(CL_ReferencedPK3List_f));
    cmd_add_command(c!("model"), Some(CL_SetModel_f));
    CL_InitRef()?;

    SCR_Init()?;

    Cbuf_Execute()?;

    Cvar_Set(c!("cl_running"), c!("1"))?;

    com_printf!(c!("----- Client Initialization Complete -----\n"));
    Ok(())
}

/*
===============
CL_Shutdown

===============
*/
pub unsafe fn CL_Shutdown() -> ComResult<()> {
    com_printf!(c!("----- CL_Shutdown -----\n"));

    if client!().shutdownRecursive != 0 {
        printf(c!("shutdownRecursive shutdown\n"));
        return Ok(());
    }
    client!().shutdownRecursive = qtrue;

    CL_Disconnect(QTRUE)?;

    S_Shutdown();
    CL_ShutdownRef();

    CL_ShutdownUI()?;

    Cmd_RemoveCommand(c!("cmd"));
    Cmd_RemoveCommand(c!("configstrings"));
    Cmd_RemoveCommand(c!("userinfo"));
    Cmd_RemoveCommand(c!("snd_restart"));
    Cmd_RemoveCommand(c!("vid_restart"));
    Cmd_RemoveCommand(c!("disconnect"));
    Cmd_RemoveCommand(c!("record"));
    Cmd_RemoveCommand(c!("demo"));
    Cmd_RemoveCommand(c!("cinematic"));
    Cmd_RemoveCommand(c!("stoprecord"));
    Cmd_RemoveCommand(c!("connect"));
    Cmd_RemoveCommand(c!("localservers"));
    Cmd_RemoveCommand(c!("globalservers"));
    Cmd_RemoveCommand(c!("rcon"));
    Cmd_RemoveCommand(c!("setenv"));
    Cmd_RemoveCommand(c!("ping"));
    Cmd_RemoveCommand(c!("serverstatus"));
    Cmd_RemoveCommand(c!("showip"));
    Cmd_RemoveCommand(c!("model"));

    Cvar_Set(c!("cl_running"), c!("0"))?;

    client!().shutdownRecursive = qfalse;

    Com_Memset(addr_of_mut!(client!().cls) as *mut c_void, 0, size_of::<clientStatic_t>());

    com_printf!(c!("-----------------------\n"));
    Ok(())
}

pub unsafe fn CL_SetServerInfo(server: *mut serverInfo_t, info: *const c_char, ping: c_int) {
    if !server.is_null() {
        if !info.is_null() {
            (*server).clients = atoi(Info_ValueForKey(info, c!("clients")));
            Q_strncpyz((*server).hostName.as_mut_ptr(), Info_ValueForKey(info, c!("hostname")), MAX_NAME_LENGTH);
            Q_strncpyz((*server).mapName.as_mut_ptr(), Info_ValueForKey(info, c!("mapname")), MAX_NAME_LENGTH);
            (*server).maxClients = atoi(Info_ValueForKey(info, c!("sv_maxclients")));
            Q_strncpyz((*server).game.as_mut_ptr(), Info_ValueForKey(info, c!("game")), MAX_NAME_LENGTH);
            (*server).gameType = atoi(Info_ValueForKey(info, c!("gametype")));
            (*server).netType = atoi(Info_ValueForKey(info, c!("nettype")));
            (*server).minPing = atoi(Info_ValueForKey(info, c!("minping")));
            (*server).maxPing = atoi(Info_ValueForKey(info, c!("maxping")));
            (*server).punkbuster = atoi(Info_ValueForKey(info, c!("punkbuster")));
        }
        (*server).ping = ping;
    }
}

pub unsafe fn CL_SetServerInfoByAddress(from: netadr_t, info: *const c_char, ping: c_int) {
    set_server_info_by_address(CLIENT.get(), from, info, ping)
}

pub unsafe fn set_server_info_by_address(ctx: &mut Client, from: netadr_t, info: *const c_char, ping: c_int) {
    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, ctx.cls.localServers[i].adr) != 0 {
            CL_SetServerInfo(&mut ctx.cls.localServers[i], info, ping);
        }
    }

    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, ctx.cls.mplayerServers[i].adr) != 0 {
            CL_SetServerInfo(&mut ctx.cls.mplayerServers[i], info, ping);
        }
    }

    for i in 0..MAX_GLOBAL_SERVERS as usize {
        if NET_CompareAdr(from, ctx.cls.globalServers[i].adr) != 0 {
            CL_SetServerInfo(&mut ctx.cls.globalServers[i], info, ping);
        }
    }

    for i in 0..MAX_OTHER_SERVERS as usize {
        if NET_CompareAdr(from, ctx.cls.favoriteServers[i].adr) != 0 {
            CL_SetServerInfo(&mut ctx.cls.favoriteServers[i], info, ping);
        }
    }
}

/*
===================
CL_ServerInfoPacket
===================
*/
pub unsafe fn CL_ServerInfoPacket(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    // one byte more than the C's, for its strncat (see the module doc)
    let mut info = [0 as c_char; MAX_INFO_STRING as usize + 1];

    let infoString = MSG_ReadString(msg)?;

    // if this isn't the correct protocol version, ignore it
    let prot = atoi(Info_ValueForKey(infoString, c!("protocol")));
    if prot != PROTOCOL_VERSION {
        com_dprintf!(c!("Different protocol info packet: %s\n"), infoString);
        return Ok(());
    }

    // iterate servers waiting for ping response
    for i in 0..MAX_PINGREQUESTS as usize {
        if client!().cl_pinglist[i].adr.port != 0
            && client!().cl_pinglist[i].time == 0
            && NET_CompareAdr(from, client!().cl_pinglist[i].adr) != 0
        {
            // calc ping time
            client!().cl_pinglist[i].time =
                client!().cls.realtime.wrapping_sub(client!().cl_pinglist[i].start).wrapping_add(1);
            com_dprintf!(c!("ping time %dms from %s\n"), client!().cl_pinglist[i].time, NET_AdrToString(from));

            // save of info
            Q_strncpyz(
                client!().cl_pinglist[i].info.as_mut_ptr(),
                infoString,
                size_of::<[c_char; MAX_INFO_STRING as usize]>() as c_int,
            );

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
            Info_SetValueForKey(client!().cl_pinglist[i].info.as_mut_ptr(), c!("nettype"), va!(c!("%d"), type_));
            CL_SetServerInfoByAddress(from, infoString, client!().cl_pinglist[i].time);

            return Ok(());
        }
    }

    // if not just sent a local broadcast or pinging local servers
    if client!().cls.pingUpdateSource != AS_LOCAL {
        return Ok(());
    }

    let mut i = 0usize;
    while i < MAX_OTHER_SERVERS as usize {
        // empty slot
        if client!().cls.localServers[i].adr.port == 0 {
            break;
        }

        // avoid duplicate
        if NET_CompareAdr(from, client!().cls.localServers[i].adr) != 0 {
            return Ok(());
        }
        i += 1;
    }

    if i == MAX_OTHER_SERVERS as usize {
        com_dprintf!(c!("MAX_OTHER_SERVERS hit, dropping infoResponse\n"));
        return Ok(());
    }

    // add this to the list
    client!().cls.numlocalservers = i as c_int + 1;
    client!().cls.localServers[i].adr = from;
    client!().cls.localServers[i].clients = 0;
    client!().cls.localServers[i].hostName[0] = 0;
    client!().cls.localServers[i].mapName[0] = 0;
    client!().cls.localServers[i].maxClients = 0;
    client!().cls.localServers[i].maxPing = 0;
    client!().cls.localServers[i].minPing = 0;
    client!().cls.localServers[i].ping = -1;
    client!().cls.localServers[i].game[0] = 0;
    client!().cls.localServers[i].gameType = 0;
    client!().cls.localServers[i].netType = from.type_ as c_int;
    client!().cls.localServers[i].punkbuster = 0;

    Q_strncpyz(info.as_mut_ptr(), MSG_ReadString(msg)?, MAX_INFO_STRING);
    let l = strlen(info.as_ptr());
    if l != 0 {
        if info[l - 1] != b'\n' as c_char {
            // strncat(info, "\n", sizeof(info))
            info[l] = b'\n' as c_char;
            info[l + 1] = 0;
        }
        com_printf!(c!("%s: %s"), NET_AdrToString(from), info.as_ptr());
    }
    Ok(())
}

/*
===================
CL_GetServerStatus
===================
*/
pub unsafe fn CL_GetServerStatus(from: netadr_t) -> *mut serverStatus_t {
    get_server_status(CLIENT.get(), from)
}

pub unsafe fn get_server_status(ctx: &mut Client, from: netadr_t) -> *mut serverStatus_t {
    for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
        if NET_CompareAdr(from, ctx.cl_serverStatusList[i].address) != 0 {
            return &mut ctx.cl_serverStatusList[i];
        }
    }
    for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
        if ctx.cl_serverStatusList[i].retrieved != 0 {
            return &mut ctx.cl_serverStatusList[i];
        }
    }
    let mut oldest: c_int = -1;
    let mut oldestTime: c_int = 0;
    for i in 0..MAX_SERVERSTATUSREQUESTS {
        if oldest == -1 || ctx.cl_serverStatusList[i as usize].startTime < oldestTime {
            oldest = i;
            oldestTime = ctx.cl_serverStatusList[i as usize].startTime;
        }
    }
    if oldest != -1 {
        return &mut ctx.cl_serverStatusList[oldest as usize];
    }
    ctx.serverStatusCount = ctx.serverStatusCount.wrapping_add(1);
    &mut ctx.cl_serverStatusList[(ctx.serverStatusCount & (MAX_SERVERSTATUSREQUESTS - 1)) as usize]
}

pub unsafe fn server_status(
    ctx: &mut Client,
    serverAddress: *mut c_char,
    serverStatusString: *mut c_char,
    maxLen: c_int,
) -> ComResult<c_int> {
    let mut to: netadr_t = zeroed();

    // if no server address then reset all server status requests
    if serverAddress.is_null() {
        for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
            ctx.cl_serverStatusList[i].address.port = 0;
            ctx.cl_serverStatusList[i].retrieved = qtrue;
        }
        return Ok(QFALSE);
    }
    // get the address
    if NET_StringToAdr(serverAddress, &mut to) == 0 {
        return Ok(QFALSE);
    }
    let serverStatus = get_server_status(ctx, to);
    // if no server status string then reset the server status request for this address
    if serverStatusString.is_null() {
        (*serverStatus).retrieved = qtrue;
        return Ok(QFALSE);
    }

    // if this server status request has the same address
    if NET_CompareAdr(to, (*serverStatus).address) != 0 {
        // if we recieved an response for this server status request
        if (*serverStatus).pending == 0 {
            Q_strncpyz(serverStatusString, (*serverStatus).string.as_ptr(), maxLen);
            (*serverStatus).retrieved = qtrue;
            (*serverStatus).startTime = 0;
            return Ok(QTRUE);
        }
        // resend the request regularly
        else if (*serverStatus).startTime < Com_Milliseconds().wrapping_sub(cl_serverStatusResendTime.get().integer())
        {
            (*serverStatus).print = qfalse;
            (*serverStatus).pending = qtrue;
            (*serverStatus).retrieved = qfalse;
            (*serverStatus).time = 0;
            (*serverStatus).startTime = Com_Milliseconds();
            net_out_of_band_print!(NS_CLIENT, to, c!("getstatus"));
            return Ok(QFALSE);
        }
    }
    // if retrieved
    else if (*serverStatus).retrieved != 0 {
        (*serverStatus).address = to;
        (*serverStatus).print = qfalse;
        (*serverStatus).pending = qtrue;
        (*serverStatus).retrieved = qfalse;
        (*serverStatus).startTime = Com_Milliseconds();
        (*serverStatus).time = 0;
        net_out_of_band_print!(NS_CLIENT, to, c!("getstatus"));
        return Ok(QFALSE);
    }
    Ok(QFALSE)
}

/*
===================
CL_ServerStatusResponse
===================
*/
pub unsafe fn CL_ServerStatusResponse(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut score: c_int;
    let mut ping: c_int;
    let mut len: usize;
    const SIZE: usize = BIG_INFO_STRING as usize;

    let mut serverStatus: *mut serverStatus_t = null_mut();
    for i in 0..MAX_SERVERSTATUSREQUESTS as usize {
        if NET_CompareAdr(from, client!().cl_serverStatusList[i].address) != 0 {
            serverStatus = &mut client!().cl_serverStatusList[i];
            break;
        }
    }
    // if we didn't request this server status
    if serverStatus.is_null() {
        return Ok(());
    }
    let string = (*serverStatus).string.as_mut_ptr();

    let mut s = MSG_ReadStringLine(msg)?;

    len = 0;
    com_sprintf!(string.add(len), (SIZE - len) as c_int, c!("%s"), s);

    if (*serverStatus).print != 0 {
        com_printf!(c!("Server settings:\n"));
        // print cvars
        while *s != 0 {
            let mut i = 0;
            while i < 2 && *s != 0 {
                if *s == b'\\' as c_char {
                    s = s.add(1);
                }
                let mut l = 0usize;
                while *s != 0 {
                    info[l] = *s;
                    l += 1;
                    if l >= MAX_INFO_STRING as usize - 1 {
                        break;
                    }
                    s = s.add(1);
                    if *s == b'\\' as c_char {
                        break;
                    }
                }
                info[l] = 0;
                if i != 0 {
                    com_printf!(c!("%s\n"), info.as_ptr());
                } else {
                    com_printf!(c!("%-24s"), info.as_ptr());
                }
                i += 1;
            }
        }
    }

    len = strlen(string);
    com_sprintf!(string.add(len), (SIZE - len) as c_int, c!("\\"));

    if (*serverStatus).print != 0 {
        com_printf!(c!("\nPlayers:\n"));
        com_printf!(c!("num: score: ping: name:\n"));
    }
    let mut i: c_int = 0;
    s = MSG_ReadStringLine(msg)?;
    while *s != 0 {
        len = strlen(string);
        com_sprintf!(string.add(len), (SIZE - len) as c_int, c!("\\%s"), s);

        if (*serverStatus).print != 0 {
            score = 0;
            ping = 0;
            sscanf(s, c!("%d %d"), &mut score as *mut c_int, &mut ping as *mut c_int);
            s = strchr(s, b' ' as c_int);
            if !s.is_null() {
                s = strchr(s.add(1), b' ' as c_int);
            }
            if !s.is_null() {
                s = s.add(1);
            } else {
                s = c!("unknown") as *mut c_char;
            }
            com_printf!(c!("%-2d   %-3d    %-3d   %s\n"), i, score, ping, s);
        }
        s = MSG_ReadStringLine(msg)?;
        i += 1;
    }
    len = strlen(string);
    com_sprintf!(string.add(len), (SIZE - len) as c_int, c!("\\"));

    (*serverStatus).time = Com_Milliseconds();
    (*serverStatus).address = from;
    (*serverStatus).pending = qfalse;
    if (*serverStatus).print != 0 {
        (*serverStatus).retrieved = qtrue;
    }
    Ok(())
}

/*
==================
CL_LocalServers_f
==================
*/
pub unsafe fn CL_LocalServers_f() -> ComResult<()> {
    com_printf!(c!("Scanning for servers on the local network...\n"));

    // reset the list, waiting for response
    client!().cls.numlocalservers = 0;
    client!().cls.pingUpdateSource = AS_LOCAL;

    for i in 0..MAX_OTHER_SERVERS as usize {
        let b = client!().cls.localServers[i].visible;
        Com_Memset(addr_of_mut!(client!().cls.localServers[i]) as *mut c_void, 0, size_of::<serverInfo_t>());
        client!().cls.localServers[i].visible = b;
    }
    let mut to: netadr_t = zeroed();
    Com_Memset(addr_of_mut!(to) as *mut c_void, 0, size_of::<netadr_t>());

    // The 'xxx' in the message is a challenge that will be echoed back
    // by the server.  We don't care about that here, but master servers
    // can use that to prevent spoofed server responses from invalid ip
    let message = b"\xff\xff\xff\xffgetinfo xxx\0".as_ptr() as *const c_char;

    // send each message twice in case one is dropped
    for _ in 0..2 {
        // send a broadcast packet on each server port
        // we support multiple server ports so a single machine
        // can nicely run multiple servers
        for j in 0..NUM_SERVER_PORTS {
            to.port = BigShort((PORT_SERVER + j) as i16) as u16;

            to.type_ = NA_BROADCAST;
            NET_SendPacket(NS_CLIENT, strlen(message) as c_int, message as *const c_void, to);
        }
    }
    Ok(())
}

/*
==================
CL_GlobalServers_f
==================
*/
pub unsafe fn CL_GlobalServers_f() -> ComResult<()> {
    // uninitialised in the C where the master's name doesn't resolve
    let mut to: netadr_t = zeroed();
    let mut command = [0 as c_char; 1024];

    if Cmd_Argc() < 3 {
        com_printf!(c!("usage: globalservers <master# 0-1> <protocol> [keywords]\n"));
        return Ok(());
    }

    client!().cls.masterNum = atoi(Cmd_Argv(1));

    com_printf!(c!("Requesting servers from the master...\n"));

    // reset the list, waiting for response
    // -1 is used to distinguish a "no response"

    if client!().cls.masterNum == 1 {
        NET_StringToAdr(MASTER_SERVER_NAME.as_ptr() as *const c_char, &mut to);
        client!().cls.nummplayerservers = -1;
        client!().cls.pingUpdateSource = AS_MPLAYER;
    } else {
        NET_StringToAdr(MASTER_SERVER_NAME.as_ptr() as *const c_char, &mut to);
        client!().cls.numglobalservers = -1;
        client!().cls.pingUpdateSource = AS_GLOBAL;
    }
    to.type_ = NA_IP;
    to.port = BigShort(PORT_MASTER as i16) as u16;

    // sprintf( command, "getservers %s", Cmd_Argv(2) ), bounded (see the
    // module doc)
    strcpy_bounded(command.as_mut_ptr(), c!("getservers "), 1024);
    strcat_bounded(command.as_mut_ptr(), Cmd_Argv(2), 1024);

    // tack on keywords
    let count = Cmd_Argc();
    for i in 3..count {
        strcat_bounded(command.as_mut_ptr(), c!(" "), 1024);
        strcat_bounded(command.as_mut_ptr(), Cmd_Argv(i), 1024);
    }

    // if we are a demo, automatically add a "demo" keyword
    if Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
        strcat_bounded(command.as_mut_ptr(), c!(" demo"), 1024);
    }

    // the command is the format (see the module doc)
    if format_without_conversions(command.as_ptr()) {
        net_out_of_band_print!(NS_SERVER, to, command.as_ptr());
    } else {
        net_out_of_band_print!(NS_SERVER, to, c!("%s"), command.as_ptr());
    }
    Ok(())
}

/*
==================
CL_GetPing
==================
*/
pub unsafe fn CL_GetPing(n: c_int, buf: *mut c_char, buflen: c_int, pingtime: *mut c_int) {
    // n is the UI's, unchecked in the C (see the module doc)
    if !(0..MAX_PINGREQUESTS).contains(&n) || client!().cl_pinglist[n as usize].adr.port == 0 {
        // empty slot
        *buf = 0;
        *pingtime = 0;
        return;
    }
    let p = &client!().cl_pinglist[n as usize];

    let str = NET_AdrToString(p.adr);
    Q_strncpyz(buf, str, buflen);

    let mut time = p.time;
    if time == 0 {
        // check for timeout
        time = client!().cls.realtime.wrapping_sub(p.start);
        let mut maxPing = Cvar_VariableIntegerValue(c!("cl_maxPing"));
        if maxPing < 100 {
            maxPing = 100;
        }
        if time < maxPing {
            // not timed out yet
            time = 0;
        }
    }

    CL_SetServerInfoByAddress(p.adr, p.info.as_ptr(), p.time);

    *pingtime = time;
}

pub unsafe fn get_ping_info(ctx: &mut Client, n: c_int, buf: *mut c_char, buflen: c_int) {
    // n unchecked in the C (see the module doc)
    if !(0..MAX_PINGREQUESTS).contains(&n) || ctx.cl_pinglist[n as usize].adr.port == 0 {
        // empty slot
        if buflen != 0 {
            *buf = 0;
        }
        return;
    }

    Q_strncpyz(buf, ctx.cl_pinglist[n as usize].info.as_ptr(), buflen);
}

/*
==================
CL_ClearPing
==================
*/
pub unsafe fn CL_ClearPing(n: c_int) {
    clear_ping(CLIENT.get(), n)
}

pub fn clear_ping(ctx: &mut Client, n: c_int) {
    if n < 0 || n >= MAX_PINGREQUESTS {
        return;
    }

    ctx.cl_pinglist[n as usize].adr.port = 0;
}

/*
==================
CL_GetPingQueueCount
==================
*/
pub unsafe fn CL_GetPingQueueCount() -> c_int {
    get_ping_queue_count(CLIENT.get())
}

pub fn get_ping_queue_count(ctx: &mut Client) -> c_int {
    let mut count = 0;

    for p in ctx.cl_pinglist.iter() {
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
pub unsafe fn CL_GetFreePing() -> *mut ping_t {
    get_free_ping(CLIENT.get())
}

pub fn get_free_ping(ctx: &mut Client) -> *mut ping_t {
    for i in 0..MAX_PINGREQUESTS as usize {
        let pingptr = &mut ctx.cl_pinglist[i];
        // find free ping slot
        if pingptr.adr.port != 0 {
            if pingptr.time == 0 {
                if ctx.cls.realtime.wrapping_sub(pingptr.start) < 500 {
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
        return pingptr;
    }

    // use oldest entry
    let mut best = 0usize;
    let mut oldest = c_int::MIN;
    for i in 0..MAX_PINGREQUESTS as usize {
        // scan for oldest
        let time = ctx.cls.realtime.wrapping_sub(ctx.cl_pinglist[i].start);
        if time > oldest {
            oldest = time;
            best = i;
        }
    }

    &mut ctx.cl_pinglist[best]
}

/*
==================
CL_Ping_f
==================
*/
pub unsafe fn CL_Ping_f() -> ComResult<()> {
    let mut to: netadr_t = zeroed();

    if Cmd_Argc() != 2 {
        com_printf!(c!("usage: ping [server]\n"));
        return Ok(());
    }

    Com_Memset(addr_of_mut!(to) as *mut c_void, 0, size_of::<netadr_t>());

    let server = Cmd_Argv(1);

    if NET_StringToAdr(server, &mut to) == 0 {
        return Ok(());
    }

    let pingptr = CL_GetFreePing();

    memcpy(addr_of_mut!((*pingptr).adr) as *mut c_void, addr_of!(to) as *const c_void, size_of::<netadr_t>());
    (*pingptr).start = client!().cls.realtime;
    (*pingptr).time = 0;

    CL_SetServerInfoByAddress((*pingptr).adr, null(), 0);

    net_out_of_band_print!(NS_CLIENT, to, c!("getinfo xxx"));
    Ok(())
}

/*
==================
CL_UpdateVisiblePings_f
==================
*/
pub unsafe fn CL_UpdateVisiblePings_f(source: c_int) -> c_int {
    let mut buff = [0 as c_char; MAX_STRING_CHARS as usize];
    let mut pingTime: c_int = 0;
    let mut status = QFALSE;

    if source < 0 || source > AS_FAVORITES {
        return QFALSE;
    }

    client!().cls.pingUpdateSource = source;

    let mut slots = CL_GetPingQueueCount();
    if slots < MAX_PINGREQUESTS {
        let server: *mut serverInfo_t;
        let len: c_int; // the array's, which the C doesn't check (see the module doc)

        // the C first sets max to MAX_GLOBAL_SERVERS or MAX_OTHER_SERVERS,
        // which every case below overwrites
        let max: c_int;
        match source {
            AS_LOCAL => {
                server = client!().cls.localServers.as_mut_ptr();
                len = MAX_OTHER_SERVERS;
                max = client!().cls.numlocalservers;
            }
            AS_MPLAYER => {
                server = client!().cls.mplayerServers.as_mut_ptr();
                len = MAX_OTHER_SERVERS;
                max = client!().cls.nummplayerservers;
            }
            AS_GLOBAL => {
                server = client!().cls.globalServers.as_mut_ptr();
                len = MAX_GLOBAL_SERVERS;
                max = client!().cls.numglobalservers;
            }
            _ => {
                // AS_FAVORITES
                server = client!().cls.favoriteServers.as_mut_ptr();
                len = MAX_OTHER_SERVERS;
                max = client!().cls.numfavoriteservers;
            }
        }
        let mut i: c_int = 0;
        while i < max && i < len {
            let si = server.add(i as usize);
            if (*si).visible != 0 {
                if (*si).ping == -1 {
                    if slots >= MAX_PINGREQUESTS {
                        break;
                    }
                    let mut j = 0usize;
                    while j < MAX_PINGREQUESTS as usize {
                        if client!().cl_pinglist[j].adr.port == 0 {
                            j += 1;
                            continue;
                        }
                        if NET_CompareAdr(client!().cl_pinglist[j].adr, (*si).adr) != 0 {
                            // already on the list
                            break;
                        }
                        j += 1;
                    }
                    if j >= MAX_PINGREQUESTS as usize {
                        status = QTRUE;
                        j = 0;
                        while j < MAX_PINGREQUESTS as usize {
                            if client!().cl_pinglist[j].adr.port == 0 {
                                break;
                            }
                            j += 1;
                        }
                        memcpy(
                            addr_of_mut!(client!().cl_pinglist[j].adr) as *mut c_void,
                            addr_of!((*si).adr) as *const c_void,
                            size_of::<netadr_t>(),
                        );
                        client!().cl_pinglist[j].start = client!().cls.realtime;
                        client!().cl_pinglist[j].time = 0;
                        net_out_of_band_print!(NS_CLIENT, client!().cl_pinglist[j].adr, c!("getinfo xxx"));
                        slots += 1;
                    }
                }
                // if the server has a ping higher than cl_maxPing or
                // the ping packet got lost
                else if (*si).ping == 0 {
                    // if we are updating global servers
                    if source == AS_GLOBAL {
                        //
                        if client!().cls.numGlobalServerAddresses > 0 {
                            // overwrite this server with one from the additional global servers
                            client!().cls.numGlobalServerAddresses -= 1;
                            CL_InitServerInfo(
                                &mut *si,
                                &client!().cls.globalServerAddresses[client!().cls.numGlobalServerAddresses as usize],
                            );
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
        if client!().cl_pinglist[i as usize].adr.port == 0 {
            continue;
        }
        CL_GetPing(i, buff.as_mut_ptr(), MAX_STRING_CHARS, &mut pingTime);
        if pingTime != 0 {
            CL_ClearPing(i);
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
pub unsafe fn CL_ServerStatus_f() -> ComResult<()> {
    let mut to: netadr_t = zeroed();
    let server: *mut c_char;

    Com_Memset(addr_of_mut!(to) as *mut c_void, 0, size_of::<netadr_t>());

    if Cmd_Argc() != 2 {
        if client!().cls.state != CA_ACTIVE || client!().clc.demoplaying != 0 {
            com_printf!(c!("Not connected to a server.\n"));
            com_printf!(c!("Usage: serverstatus [server]\n"));
            return Ok(());
        }
        server = client!().cls.servername.as_mut_ptr();
    } else {
        server = Cmd_Argv(1);
    }

    if NET_StringToAdr(server, &mut to) == 0 {
        return Ok(());
    }

    net_out_of_band_print!(NS_CLIENT, to, c!("getstatus"));

    let serverStatus = CL_GetServerStatus(to);
    (*serverStatus).address = to;
    (*serverStatus).print = qtrue;
    (*serverStatus).pending = qtrue;
    Ok(())
}

/*
==================
CL_ShowIP_f
==================
*/
pub unsafe fn CL_ShowIP_f() -> ComResult<()> {
    Sys_ShowIP();
    Ok(())
}

/*
=================
bool CL_CDKeyValidate
=================
*/
pub unsafe fn CL_CDKeyValidate(mut key: *const c_char, checksum: *const c_char) -> c_int {
    let mut chs = [0 as c_char; 3];

    let len = strlen(key) as c_int;
    if len != CDKEY_LEN {
        return QFALSE;
    }

    if !checksum.is_null() && strlen(checksum) as c_int != CDCHKSUM_LEN {
        return QFALSE;
    }

    let mut sum: u8 = 0;
    // for loop gets rid of conditional assignment warning
    for _ in 0..len {
        let mut ch = *key;
        key = key.add(1);
        if ch >= b'a' as c_char && ch <= b'z' as c_char {
            ch -= 32;
        }
        match ch as u8 {
            b'2' | b'3' | b'7' | b'A' | b'B' | b'C' | b'D' | b'G' | b'H' | b'J' | b'L' | b'P' | b'R' | b'S' | b'T'
            | b'W' => {
                sum = sum.wrapping_add(ch as u8);
                continue;
            }
            _ => {
                return QFALSE;
            }
        }
    }

    sprintf(chs.as_mut_ptr(), c!("%02x"), sum as c_int);

    if !checksum.is_null() && Q_stricmp(chs.as_ptr(), checksum) == 0 {
        return QTRUE;
    }

    if checksum.is_null() {
        return QTRUE;
    }

    QFALSE
}
