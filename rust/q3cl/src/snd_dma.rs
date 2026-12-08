//! snd_dma.c: main control for any streaming sound output device: the
//! sound registry, channels, spatialization, looping sounds, raw (music
//! and cinematic) samples, the background track and S_Update.
//!
//! Ported line for line. Float expressions keep the C's types: where the C
//! mixes in a double (`0.5 * (1.0 + dot)`, `sane*dma.speed*0.01`) the port
//! widens at the same point.
//!
//! Found in the C (bounds the port stops at):
//! - S_StartSound's "double sound start" loop steps `ch` and indexes
//!   `ch[i]`, so it reads s_channels[2i]: past the array for i >= 48. The
//!   port looks only at the entries inside it.
//! - S_StartSound's last fallback, when no other channel can be taken,
//!   reads the channel one past the end of s_channels (and loops on from
//!   there). The port treats that as not the listener's ("dropping
//!   sound").
//! - S_StartSound and S_UpdateEntityPosition accept entityNum ==
//!   MAX_GENTITIES (`> MAX_GENTITIES` is checked), one past loopSounds;
//!   S_AddLoopingSound, S_AddRealLoopingSound and S_StopLoopingSound check
//!   nothing. The port ignores those calls for an entity outside
//!   0..MAX_GENTITIES-1 (S_UpdateEntityPosition keeps its Com_Error for
//!   the range the C checks), and S_Respatialize uses the origin (0,0,0)
//!   for a channel of entity MAX_GENTITIES.
//! - S_Update with s_show 2 passes ints to "%f" (and then the name's
//!   pointer is taken from the wrong register: the C crashes). The port
//!   prints the volumes as doubles.
//! - S_StartBackgroundTrack divides the data length by width*channels,
//!   which is 0 for a file of fewer than 8 bits or no channels (a crash
//!   in the C). The port refuses the file ("No data chunk in %s").
//! - FGetLittleLong/FGetLittleShort return an uninitialised value after a
//!   short read; the port's is 0.
//! - S_SoundInfo_f prints dma.buffer with "%x", which takes the low 32 bits
//!   of the pointer on x86-64; the port passes those.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::mem::size_of;

use crate::shared::*;
use crate::snd_mem::{SND_free, SND_malloc, SND_setup, S_DisplayFreeMemory, S_LoadSound};
use crate::snd_mix::S_PaintChannels;

pub static mut s_backgroundFile: fileHandle_t = 0;
pub static mut s_backgroundInfo: wavinfo_t =
    wavinfo_t { format: 0, rate: 0, width: 0, channels: 0, samples: 0, dataofs: 0 };
//int			s_nextWavChunk;
pub static mut s_backgroundSamples: c_int = 0;
pub static mut s_backgroundLoop: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

// =======================================================================
// Internal sound data & structures
// =======================================================================

// only begin attenuating sound volumes when outside the FULLVOLUME range
const SOUND_FULLVOLUME: c_int = 80;

const SOUND_ATTENUATE: f32 = 0.0008f32;

const ZERO_CHANNEL: channel_t = unsafe { std::mem::zeroed() };

#[no_mangle]
pub static mut s_channels: [channel_t; MAX_CHANNELS as usize] = [ZERO_CHANNEL; MAX_CHANNELS as usize];
#[no_mangle]
pub static mut loop_channels: [channel_t; MAX_CHANNELS as usize] = [ZERO_CHANNEL; MAX_CHANNELS as usize];
#[no_mangle]
pub static mut numLoopChannels: c_int = 0;

pub static mut s_soundStarted: c_int = 0;
pub static mut s_soundMuted: c_int = 0;

#[no_mangle]
pub static mut dma: dma_t =
    dma_t { channels: 0, samples: 0, submission_chunk: 0, samplebits: 0, speed: 0, buffer: null_mut() };

pub static mut listener_number: c_int = 0;
pub static mut listener_origin: vec3_t = [0.0; 3];
pub static mut listener_axis: [vec3_t; 3] = [[0.0; 3]; 3];

/// sample PAIRS
#[no_mangle]
pub static mut s_soundtime: c_int = 0;
/// sample PAIRS
#[no_mangle]
pub static mut s_paintedtime: c_int = 0;

// MAX_SFX may be larger than MAX_SOUNDS because
// of custom player sounds
pub const MAX_SFX: usize = 4096;
const ZERO_SFX: sfx_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut s_knownSfx: [sfx_t; MAX_SFX] = [ZERO_SFX; MAX_SFX];
#[no_mangle]
pub static mut s_numSfx: c_int = 0;

pub const LOOP_HASH: usize = 128;
pub static mut sfxHash: [*mut sfx_t; LOOP_HASH] = [null_mut(); LOOP_HASH];

#[no_mangle]
pub static mut s_volume: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_testsound: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_khz: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_show: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_mixahead: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_mixPreStep: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_musicVolume: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_separation: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut s_doppler: *mut cvar_t = null_mut();

const ZERO_LOOP: loopSound_t = unsafe { std::mem::zeroed() };
pub static mut loopSounds: [loopSound_t; MAX_GENTITIES as usize] = [ZERO_LOOP; MAX_GENTITIES as usize];
pub static mut freelist: *mut channel_t = null_mut();

#[no_mangle]
pub static mut s_rawend: c_int = 0;
#[no_mangle]
pub static mut s_rawsamples: [portable_samplepair_t; MAX_RAW_SAMPLES as usize] =
    [portable_samplepair_t { left: 0, right: 0 }; MAX_RAW_SAMPLES as usize];

/// loopSounds[entityNum], None outside the array (see the module doc)
#[inline]
unsafe fn loop_sound(entityNum: c_int) -> Option<&'static mut loopSound_t> {
    if (0..MAX_GENTITIES).contains(&entityNum) {
        Some(&mut *addr_of_mut!(loopSounds[entityNum as usize]))
    } else {
        None
    }
}

// ====================================================================
// User-setable variables
// ====================================================================

#[no_mangle]
pub unsafe extern "C" fn S_SoundInfo_f() {
    Com_Printf(c!("----- Sound Info -----\n"));
    if s_soundStarted == 0 {
        Com_Printf(c!("sound system not started\n"));
    } else {
        if s_soundMuted != 0 {
            Com_Printf(c!("sound system is muted\n"));
        }

        Com_Printf(c!("%5d stereo\n"), dma.channels - 1);
        Com_Printf(c!("%5d samples\n"), dma.samples);
        Com_Printf(c!("%5d samplebits\n"), dma.samplebits);
        Com_Printf(c!("%5d submission_chunk\n"), dma.submission_chunk);
        Com_Printf(c!("%5d speed\n"), dma.speed);
        Com_Printf(c!("0x%x dma buffer\n"), dma.buffer as usize as c_uint);
        if s_backgroundFile != 0 {
            Com_Printf(c!("Background file: %s\n"), s_backgroundLoop.as_ptr());
        } else {
            Com_Printf(c!("No background file.\n"));
        }
    }
    Com_Printf(c!("----------------------\n"));
}

#[no_mangle]
pub unsafe extern "C" fn S_Init() {
    Com_Printf(c!("\n------- sound initialization -------\n"));

    s_volume = Cvar_Get(c!("s_volume"), c!("0.8"), CVAR_ARCHIVE as c_int);
    s_musicVolume = Cvar_Get(c!("s_musicvolume"), c!("0.25"), CVAR_ARCHIVE as c_int);
    s_separation = Cvar_Get(c!("s_separation"), c!("0.5"), CVAR_ARCHIVE as c_int);
    s_doppler = Cvar_Get(c!("s_doppler"), c!("1"), CVAR_ARCHIVE as c_int);
    s_khz = Cvar_Get(c!("s_khz"), c!("22"), CVAR_ARCHIVE as c_int);
    s_mixahead = Cvar_Get(c!("s_mixahead"), c!("0.2"), CVAR_ARCHIVE as c_int);

    s_mixPreStep = Cvar_Get(c!("s_mixPreStep"), c!("0.05"), CVAR_ARCHIVE as c_int);
    s_show = Cvar_Get(c!("s_show"), c!("0"), CVAR_CHEAT as c_int);
    s_testsound = Cvar_Get(c!("s_testsound"), c!("0"), CVAR_CHEAT as c_int);

    let cv = Cvar_Get(c!("s_initsound"), c!("1"), 0);
    if (*cv).integer == 0 {
        Com_Printf(c!("not initializing.\n"));
        Com_Printf(c!("------------------------------------\n"));
        return;
    }

    Cmd_AddCommand(c!("play"), Some(S_Play_f));
    Cmd_AddCommand(c!("music"), Some(S_Music_f));
    Cmd_AddCommand(c!("s_list"), Some(S_SoundList_f));
    Cmd_AddCommand(c!("s_info"), Some(S_SoundInfo_f));
    Cmd_AddCommand(c!("s_stop"), Some(S_StopAllSounds));

    let r = SNDDMA_Init();
    Com_Printf(c!("------------------------------------\n"));

    if r != 0 {
        s_soundStarted = 1;
        s_soundMuted = 1;
        //		s_numSfx = 0;

        Com_Memset(addr_of_mut!(sfxHash) as *mut c_void, 0, size_of::<*mut sfx_t>() * LOOP_HASH);

        s_soundtime = 0;
        s_paintedtime = 0;

        S_StopAllSounds();

        S_SoundInfo_f();
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_ChannelFree(v: *mut channel_t) {
    (*v).thesfx = null_mut();
    *(v as *mut *mut channel_t) = freelist;
    freelist = v;
}

#[no_mangle]
pub unsafe extern "C" fn S_ChannelMalloc() -> *mut channel_t {
    if freelist.is_null() {
        return null_mut();
    }
    let v = freelist;
    freelist = *(freelist as *mut *mut channel_t);
    (*v).allocTime = Com_Milliseconds();
    v
}

#[no_mangle]
pub unsafe extern "C" fn S_ChannelSetup() {
    // clear all the sounds so they don't
    Com_Memset(addr_of_mut!(s_channels) as *mut c_void, 0, size_of::<[channel_t; MAX_CHANNELS as usize]>());

    let p = addr_of_mut!(s_channels) as *mut channel_t;
    let mut q = p.add(MAX_CHANNELS as usize);
    loop {
        q = q.offset(-1);
        if q <= p {
            break;
        }
        *(q as *mut *mut channel_t) = q.offset(-1);
    }

    *(q as *mut *mut channel_t) = null_mut();
    freelist = p.add(MAX_CHANNELS as usize - 1);
    Com_DPrintf(c!("Channel memory manager started\n"));
}

// =======================================================================
// Shutdown sound engine
// =======================================================================

#[no_mangle]
pub unsafe extern "C" fn S_Shutdown() {
    if s_soundStarted == 0 {
        return;
    }

    SNDDMA_Shutdown();

    s_soundStarted = 0;

    Cmd_RemoveCommand(c!("play"));
    Cmd_RemoveCommand(c!("music"));
    Cmd_RemoveCommand(c!("stopsound"));
    Cmd_RemoveCommand(c!("soundlist"));
    Cmd_RemoveCommand(c!("soundinfo"));
}

// =======================================================================
// Load a sound
// =======================================================================

/// return a hash value for the sfx name
pub unsafe fn S_HashSFXName(name: *const c_char) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while *name.offset(i as isize) != 0 {
        let mut letter = tolower(*name.offset(i as isize) as c_int) as c_char;
        if letter == b'.' as c_char {
            break; // don't include extension
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char; // damn path names
        }
        hash = hash.wrapping_add((letter as c_int).wrapping_mul(i + 119));
        i += 1;
    }
    hash &= LOOP_HASH as c_int - 1;
    hash
}

/// Will allocate a new sfx if it isn't found
pub unsafe fn S_FindName(name: *const c_char) -> *mut sfx_t {
    if name.is_null() {
        Com_Error(ERR_FATAL as c_int, c!("S_FindName: NULL\n"));
    }
    if *name == 0 {
        Com_Error(ERR_FATAL as c_int, c!("S_FindName: empty name\n"));
    }

    if strlen(name) >= MAX_QPATH as usize {
        Com_Error(ERR_FATAL as c_int, c!("Sound name too long: %s"), name);
    }

    let hash = S_HashSFXName(name);

    let mut sfx = sfxHash[hash as usize];
    // see if already loaded
    while !sfx.is_null() {
        if Q_stricmp((*sfx).soundName.as_ptr(), name) == 0 {
            return sfx;
        }
        sfx = (*sfx).next;
    }

    // find a free sfx
    let mut i: c_int = 0;
    while i < s_numSfx {
        if s_knownSfx[i as usize].soundName[0] == 0 {
            break;
        }
        i += 1;
    }

    if i == s_numSfx {
        if s_numSfx == MAX_SFX as c_int {
            Com_Error(ERR_FATAL as c_int, c!("S_FindName: out of sfx_t"));
        }
        s_numSfx += 1;
    }

    sfx = addr_of_mut!(s_knownSfx[i as usize]);
    Com_Memset(sfx as *mut c_void, 0, size_of::<sfx_t>());
    strcpy((*sfx).soundName.as_mut_ptr(), name);

    (*sfx).next = sfxHash[hash as usize];
    sfxHash[hash as usize] = sfx;

    sfx
}

#[no_mangle]
pub unsafe extern "C" fn S_DefaultSound(sfx: *mut sfx_t) {
    (*sfx).soundLength = 512;
    (*sfx).soundData = SND_malloc();
    (*(*sfx).soundData).next = null_mut();

    for i in 0..(*sfx).soundLength {
        (*(*sfx).soundData).sndChunk[i as usize] = i as i16;
    }
}

/// Disables sounds until the next S_BeginRegistration. This is called when
/// the hunk is cleared and the sounds are no longer valid.
#[no_mangle]
pub unsafe extern "C" fn S_DisableSounds() {
    S_StopAllSounds();
    s_soundMuted = 1;
}

#[no_mangle]
pub unsafe extern "C" fn S_BeginRegistration() {
    s_soundMuted = 0; // we can play again

    if s_numSfx == 0 {
        SND_setup();

        s_numSfx = 0;
        Com_Memset(addr_of_mut!(s_knownSfx) as *mut c_void, 0, size_of::<[sfx_t; MAX_SFX]>());
        Com_Memset(addr_of_mut!(sfxHash) as *mut c_void, 0, size_of::<*mut sfx_t>() * LOOP_HASH);

        S_RegisterSound(c!("sound/feedback/hit.wav"), 0); // changed to a sound in baseq3
    }
}

/// Creates a default buzz sound if the file can't be loaded
#[no_mangle]
pub unsafe extern "C" fn S_RegisterSound(name: *const c_char, _compressed: c_int) -> sfxHandle_t {
    // the C sets `compressed = qfalse` here and never reads it again
    if s_soundStarted == 0 {
        return 0;
    }

    if strlen(name) >= MAX_QPATH as usize {
        Com_Printf(c!("Sound name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sfx = S_FindName(name);
    if !(*sfx).soundData.is_null() {
        if (*sfx).defaultSound != 0 {
            Com_Printf(c!("^3WARNING: could not find %s - using default\n"), (*sfx).soundName.as_ptr());
            return 0;
        }
        return sfx.offset_from(addr_of!(s_knownSfx) as *const sfx_t) as sfxHandle_t;
    }

    (*sfx).inMemory = 0;
    (*sfx).soundCompressed = QFALSE as qboolean;

    S_memoryLoad(sfx);

    if (*sfx).defaultSound != 0 {
        Com_Printf(c!("^3WARNING: could not find %s - using default\n"), (*sfx).soundName.as_ptr());
        return 0;
    }

    sfx.offset_from(addr_of!(s_knownSfx) as *const sfx_t) as sfxHandle_t
}

#[no_mangle]
pub unsafe extern "C" fn S_memoryLoad(sfx: *mut sfx_t) {
    // load the sound file
    if S_LoadSound(sfx) == 0 {
        //		Com_Printf( S_COLOR_YELLOW "WARNING: couldn't load sound: %s\n", sfx->soundName );
        (*sfx).defaultSound = 1;
    }
    (*sfx).inMemory = 1;
}

//=============================================================================

/// Used for spatializing s_channels
#[no_mangle]
pub unsafe extern "C" fn S_SpatializeOrigin(
    origin: *mut f32,
    master_vol: c_int,
    left_vol: *mut c_int,
    right_vol: *mut c_int,
) {
    let dot: f32;
    let mut dist: f32;
    let lscale: f32;
    let rscale: f32;
    let mut scale: f32;
    let mut source_vec: vec3_t = [0.0; 3];
    let mut vec: vec3_t = [0.0; 3];

    let dist_mult: f32 = SOUND_ATTENUATE;

    // calculate stereo seperation and distance attenuation
    VectorSubtract(&*(origin as *const vec3_t), &*addr_of!(listener_origin), &mut source_vec);

    dist = VectorNormalize(source_vec.as_mut_ptr());
    dist -= SOUND_FULLVOLUME as f32;
    if dist < 0.0 {
        dist = 0.0; // close enough to be at full volume
    }
    dist *= dist_mult; // different attenuation levels

    VectorRotate(source_vec.as_ptr(), addr_of!(listener_axis) as *const _, vec.as_mut_ptr());

    dot = -vec[1];

    if dma.channels == 1 {
        // no attenuation = no spatialization
        rscale = 1.0;
        lscale = 1.0;
    } else {
        let mut r = (0.5 * (1.0 + dot as f64)) as f32;
        let mut l = (0.5 * (1.0 - dot as f64)) as f32;
        //rscale = s_separation->value + ( 1.0 - s_separation->value ) * dot;
        //lscale = s_separation->value - ( 1.0 - s_separation->value ) * dot;
        if r < 0.0 {
            r = 0.0;
        }
        if l < 0.0 {
            l = 0.0;
        }
        rscale = r;
        lscale = l;
    }

    // add in distance effect
    scale = ((1.0 - dist as f64) * rscale as f64) as f32;
    *right_vol = c_ftoi(master_vol as f32 * scale);
    if *right_vol < 0 {
        *right_vol = 0;
    }

    scale = ((1.0 - dist as f64) * lscale as f64) as f32;
    *left_vol = c_ftoi(master_vol as f32 * scale);
    if *left_vol < 0 {
        *left_vol = 0;
    }
}

// =======================================================================
// Start a sound effect
// =======================================================================

/// Validates the parms and ques the sound up. if pos is NULL, the sound
/// will be dynamically sourced from the entity. Entchannel 0 will never
/// override a playing sound
#[no_mangle]
pub unsafe extern "C" fn S_StartSound(origin: *mut f32, entityNum: c_int, entchannel: c_int, sfxHandle: sfxHandle_t) {
    let mut ch: *mut channel_t;
    let mut oldest: c_int;
    let mut chosen: c_int;

    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    if origin.is_null() && (entityNum < 0 || entityNum > MAX_GENTITIES) {
        Com_Error(ERR_DROP as c_int, c!("S_StartSound: bad entitynum %i"), entityNum);
    }

    if sfxHandle < 0 || sfxHandle >= s_numSfx {
        Com_Printf(c!("^3"), sfxHandle);
        return;
    }

    let sfx = addr_of_mut!(s_knownSfx[sfxHandle as usize]);

    if (*sfx).inMemory == 0 {
        S_memoryLoad(sfx);
    }

    if (*s_show).integer == 1 {
        Com_Printf(c!("%i : %s\n"), s_paintedtime, (*sfx).soundName.as_ptr());
    }

    let time = Com_Milliseconds();

    //	Com_Printf("playing %s\n", sfx->soundName);
    // pick a channel to play on

    let mut allowed: c_int = 4;
    if entityNum == listener_number {
        allowed = 8;
    }

    let base = addr_of_mut!(s_channels) as *mut channel_t;
    let mut inplay: c_int = 0;
    for i in 0..MAX_CHANNELS {
        // the C's ch[i] with ch at s_channels+i: s_channels[2i], which runs
        // past the array (see the module doc)
        let k = 2 * i;
        if k >= MAX_CHANNELS {
            break;
        }
        let c = &*base.add(k as usize);
        if c.entnum == entityNum && c.thesfx == sfx {
            if time.wrapping_sub(c.allocTime) < 50 {
                //				if (Cvar_VariableValue( "cg_showmiss" )) {
                //					Com_Printf("double sound start\n");
                //				}
                return;
            }
            inplay += 1;
        }
    }

    if inplay > allowed {
        return;
    }

    (*sfx).lastTimeUsed = time;

    ch = S_ChannelMalloc(); // entityNum, entchannel);
    if ch.is_null() {
        ch = base;

        oldest = (*sfx).lastTimeUsed;
        chosen = -1;
        for i in 0..MAX_CHANNELS {
            if (*ch).entnum != listener_number
                && (*ch).entnum == entityNum
                && (*ch).allocTime < oldest
                && (*ch).entchannel != CHAN_ANNOUNCER as c_int
            {
                oldest = (*ch).allocTime;
                chosen = i;
            }
            ch = ch.add(1);
        }
        if chosen == -1 {
            ch = base;
            for i in 0..MAX_CHANNELS {
                if (*ch).entnum != listener_number
                    && (*ch).allocTime < oldest
                    && (*ch).entchannel != CHAN_ANNOUNCER as c_int
                {
                    oldest = (*ch).allocTime;
                    chosen = i;
                }
                ch = ch.add(1);
            }
            if chosen == -1 {
                // the C reads the channel past the end of s_channels here,
                // and on from it (see the module doc)
                Com_Printf(c!("dropping sound\n"));
                return;
            }
        }
        ch = base.add(chosen as usize);
        (*ch).allocTime = (*sfx).lastTimeUsed;
    }

    if !origin.is_null() {
        VectorCopy(&*(origin as *const vec3_t), &mut (*ch).origin);
        (*ch).fixed_origin = qtrue;
    } else {
        (*ch).fixed_origin = qfalse;
    }

    (*ch).master_vol = 127;
    (*ch).entnum = entityNum;
    (*ch).thesfx = sfx;
    (*ch).startSample = START_SAMPLE_IMMEDIATE;
    (*ch).entchannel = entchannel;
    (*ch).leftvol = (*ch).master_vol; // these will get calced at next spatialize
    (*ch).rightvol = (*ch).master_vol; // unless the game isn't running
    (*ch).doppler = qfalse;
}

#[no_mangle]
pub unsafe extern "C" fn S_StartLocalSound(sfxHandle: sfxHandle_t, channelNum: c_int) {
    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    if sfxHandle < 0 || sfxHandle >= s_numSfx {
        Com_Printf(c!("^3"), sfxHandle);
        return;
    }

    S_StartSound(null_mut(), listener_number, channelNum, sfxHandle);
}

/// If we are about to perform file access, clear the buffer so sound
/// doesn't stutter.
#[no_mangle]
pub unsafe extern "C" fn S_ClearSoundBuffer() {
    if s_soundStarted == 0 {
        return;
    }

    // stop looping sounds
    Com_Memset(addr_of_mut!(loopSounds) as *mut c_void, 0, MAX_GENTITIES as usize * size_of::<loopSound_t>());
    Com_Memset(addr_of_mut!(loop_channels) as *mut c_void, 0, MAX_CHANNELS as usize * size_of::<channel_t>());
    numLoopChannels = 0;

    S_ChannelSetup();

    s_rawend = 0;

    let clear: c_int = if dma.samplebits == 8 { 0x80 } else { 0 };

    SNDDMA_BeginPainting();
    if !dma.buffer.is_null() {
        // TTimo: due to a particular bug workaround in linux sound code,
        //   have to optionally use a custom C implementation of Com_Memset
        //   not affecting win32, we have #define Snd_Memset Com_Memset
        // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=371
        Snd_Memset(
            dma.buffer as *mut c_void,
            clear,
            (dma.samples.wrapping_mul(dma.samplebits) / 8) as isize as usize,
        );
    }
    SNDDMA_Submit();
}

#[no_mangle]
pub unsafe extern "C" fn S_StopAllSounds() {
    if s_soundStarted == 0 {
        return;
    }

    // stop the background music
    S_StopBackgroundTrack();

    S_ClearSoundBuffer();
}

/*
==============================================================

continuous looping sounds are added each frame

==============================================================
*/

#[no_mangle]
pub unsafe extern "C" fn S_StopLoopingSound(entityNum: c_int) {
    // the C writes outside loopSounds here (see the module doc)
    let Some(l) = loop_sound(entityNum) else { return };
    l.active = qfalse;
    //	loopSounds[entityNum].sfx = 0;
    l.kill = qfalse;
}

#[no_mangle]
pub unsafe extern "C" fn S_ClearLoopingSounds(killall: c_int) {
    for i in 0..MAX_GENTITIES as usize {
        if killall != 0
            || loopSounds[i].kill == qtrue
            || (!loopSounds[i].sfx.is_null() && (*loopSounds[i].sfx).soundLength == 0)
        {
            loopSounds[i].kill = qfalse;
            S_StopLoopingSound(i as c_int);
        }
    }
    numLoopChannels = 0;
}

/// Called during entity generation for a frame. Include velocity in case I
/// get around to doing doppler...
#[no_mangle]
pub unsafe extern "C" fn S_AddLoopingSound(
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) {
    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    if sfxHandle < 0 || sfxHandle >= s_numSfx {
        Com_Printf(c!("^3"), sfxHandle);
        return;
    }

    let sfx = addr_of_mut!(s_knownSfx[sfxHandle as usize]);

    if (*sfx).inMemory == 0 {
        S_memoryLoad(sfx);
    }

    if (*sfx).soundLength == 0 {
        Com_Error(ERR_DROP as c_int, c!("%s has length 0"), (*sfx).soundName.as_ptr());
    }

    // the C writes outside loopSounds here (see the module doc)
    let Some(l) = loop_sound(entityNum) else { return };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
    VectorCopy(&*(velocity as *const vec3_t), &mut l.velocity);
    l.active = qtrue;
    l.kill = qtrue;
    l.doppler = qfalse;
    l.oldDopplerScale = 1.0;
    l.dopplerScale = 1.0;
    l.sfx = sfx;

    if (*s_doppler).integer != 0 && VectorLengthSquared(&*(velocity as *const vec3_t)) as f64 > 0.0 {
        let mut out: vec3_t = [0.0; 3];
        let lena: f32;
        let lenb: f32;

        l.doppler = qtrue;
        let lo = loop_sound(listener_number).map(|x| x.origin).unwrap_or([0.0; 3]);
        lena = DistanceSquared(&lo, &l.origin);
        VectorAdd(&l.origin, &l.velocity, &mut out);
        lenb = DistanceSquared(&lo, &out);
        if l.framenum.wrapping_add(1) != crate::cl_main::cls.framecount {
            l.oldDopplerScale = 1.0;
        } else {
            l.oldDopplerScale = l.dopplerScale;
        }
        l.dopplerScale = lenb / (lena * 100.0);
        if l.dopplerScale as f64 <= 1.0 {
            l.doppler = qfalse; // don't bother doing the math
        }
    }

    l.framenum = crate::cl_main::cls.framecount;
}

/// Called during entity generation for a frame. Include velocity in case I
/// get around to doing doppler...
#[no_mangle]
pub unsafe extern "C" fn S_AddRealLoopingSound(
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) {
    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    if sfxHandle < 0 || sfxHandle >= s_numSfx {
        Com_Printf(c!("^3"), sfxHandle);
        return;
    }

    let sfx = addr_of_mut!(s_knownSfx[sfxHandle as usize]);

    if (*sfx).inMemory == 0 {
        S_memoryLoad(sfx);
    }

    if (*sfx).soundLength == 0 {
        Com_Error(ERR_DROP as c_int, c!("%s has length 0"), (*sfx).soundName.as_ptr());
    }
    // the C writes outside loopSounds here (see the module doc)
    let Some(l) = loop_sound(entityNum) else { return };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
    VectorCopy(&*(velocity as *const vec3_t), &mut l.velocity);
    l.sfx = sfx;
    l.active = qtrue;
    l.kill = qfalse;
    l.doppler = qfalse;
}

pub static mut loopFrame: c_int = 0;

/// Spatialize all of the looping sounds. All sounds are on the same cycle,
/// so any duplicates can just sum up the channel multipliers.
#[no_mangle]
pub unsafe extern "C" fn S_AddLoopSounds() {
    let mut left_total: c_int = 0;
    let mut right_total: c_int = 0;
    let mut left: c_int = 0;
    let mut right: c_int = 0;

    numLoopChannels = 0;

    let time = Com_Milliseconds();

    loopFrame = loopFrame.wrapping_add(1);
    for i in 0..MAX_GENTITIES as usize {
        let loop_ = addr_of_mut!(loopSounds[i]);
        if (*loop_).active == 0 || (*loop_).mergeFrame == loopFrame {
            continue; // already merged into an earlier sound
        }

        if (*loop_).kill != 0 {
            S_SpatializeOrigin((*loop_).origin.as_mut_ptr(), 127, &mut left_total, &mut right_total);
        // 3d
        } else {
            S_SpatializeOrigin((*loop_).origin.as_mut_ptr(), 90, &mut left_total, &mut right_total);
            // sphere
        }

        (*(*loop_).sfx).lastTimeUsed = time;

        for j in i + 1..MAX_GENTITIES as usize {
            let loop2 = addr_of_mut!(loopSounds[j]);
            if (*loop2).active == 0 || (*loop2).doppler != 0 || (*loop2).sfx != (*loop_).sfx {
                continue;
            }
            (*loop2).mergeFrame = loopFrame;

            if (*loop2).kill != 0 {
                S_SpatializeOrigin((*loop2).origin.as_mut_ptr(), 127, &mut left, &mut right);
            // 3d
            } else {
                S_SpatializeOrigin((*loop2).origin.as_mut_ptr(), 90, &mut left, &mut right);
                // sphere
            }

            (*(*loop2).sfx).lastTimeUsed = time;
            left_total = left_total.wrapping_add(left);
            right_total = right_total.wrapping_add(right);
        }
        if left_total == 0 && right_total == 0 {
            continue; // not audible
        }

        // allocate a channel
        let ch = addr_of_mut!(loop_channels[numLoopChannels as usize]);

        if left_total > 255 {
            left_total = 255;
        }
        if right_total > 255 {
            right_total = 255;
        }

        (*ch).master_vol = 127;
        (*ch).leftvol = left_total;
        (*ch).rightvol = right_total;
        (*ch).thesfx = (*loop_).sfx;
        (*ch).doppler = (*loop_).doppler;
        (*ch).dopplerScale = (*loop_).dopplerScale;
        (*ch).oldDopplerScale = (*loop_).oldDopplerScale;
        numLoopChannels += 1;
        if numLoopChannels == MAX_CHANNELS {
            return;
        }
    }
}

//=============================================================================

/// If raw data has been loaded in little endien binary form, this must be
/// done. If raw data was calculated, as with ADPCM, this should not be
/// called.
#[no_mangle]
pub unsafe extern "C" fn S_ByteSwapRawSamples(mut samples: c_int, width: c_int, s_channels_: c_int, data: *const u8) {
    if width != 2 {
        return;
    }
    if LittleShort(256) == 256 {
        return;
    }

    if s_channels_ == 2 {
        samples <<= 1;
    }
    for i in 0..samples.max(0) as usize {
        let p = (data as *mut i16).add(i);
        *p = LittleShort(*p);
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_GetRawSamplePointer() -> *mut portable_samplepair_t {
    addr_of_mut!(s_rawsamples) as *mut portable_samplepair_t
}

/// Music streaming
#[no_mangle]
pub unsafe extern "C" fn S_RawSamples(
    samples: c_int,
    rate: c_int,
    width: c_int,
    s_channels_: c_int,
    data: *const u8,
    volume: f32,
) {
    let mut src: c_int;
    let mut dst: c_int;
    let scale: f32;
    let mut intVolume: c_int;

    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    intVolume = c_ftoi(256.0 * volume);

    if s_rawend < s_soundtime {
        Com_DPrintf(c!("S_RawSamples: resetting minimum: %i < %i\n"), s_rawend, s_soundtime);
        s_rawend = s_soundtime;
    }

    scale = rate as f32 / dma.speed as f32;

    //Com_Printf ("%i < %i < %i\n", s_soundtime, s_paintedtime, s_rawend);
    let d16 = data as *const i16;
    let d8 = data as *const i8;
    if s_channels_ == 2 && width == 2 {
        if scale as f64 == 1.0 {
            // optimized case
            for i in 0..samples.max(0) as isize {
                dst = s_rawend & (MAX_RAW_SAMPLES - 1);
                s_rawend = s_rawend.wrapping_add(1);
                s_rawsamples[dst as usize].left = (*d16.offset(i * 2) as c_int).wrapping_mul(intVolume);
                s_rawsamples[dst as usize].right = (*d16.offset(i * 2 + 1) as c_int).wrapping_mul(intVolume);
            }
        } else {
            let mut i: c_int = 0;
            loop {
                src = c_ftoi(i as f32 * scale);
                if src >= samples {
                    break;
                }
                dst = s_rawend & (MAX_RAW_SAMPLES - 1);
                s_rawend = s_rawend.wrapping_add(1);
                s_rawsamples[dst as usize].left = (*d16.offset(src as isize * 2) as c_int).wrapping_mul(intVolume);
                s_rawsamples[dst as usize].right =
                    (*d16.offset(src as isize * 2 + 1) as c_int).wrapping_mul(intVolume);
                i = i.wrapping_add(1);
            }
        }
    } else if s_channels_ == 1 && width == 2 {
        let mut i: c_int = 0;
        loop {
            src = c_ftoi(i as f32 * scale);
            if src >= samples {
                break;
            }
            dst = s_rawend & (MAX_RAW_SAMPLES - 1);
            s_rawend = s_rawend.wrapping_add(1);
            s_rawsamples[dst as usize].left = (*d16.offset(src as isize) as c_int).wrapping_mul(intVolume);
            s_rawsamples[dst as usize].right = (*d16.offset(src as isize) as c_int).wrapping_mul(intVolume);
            i = i.wrapping_add(1);
        }
    } else if s_channels_ == 2 && width == 1 {
        intVolume = intVolume.wrapping_mul(256);

        let mut i: c_int = 0;
        loop {
            src = c_ftoi(i as f32 * scale);
            if src >= samples {
                break;
            }
            dst = s_rawend & (MAX_RAW_SAMPLES - 1);
            s_rawend = s_rawend.wrapping_add(1);
            s_rawsamples[dst as usize].left = (*d8.offset(src as isize * 2) as c_int).wrapping_mul(intVolume);
            s_rawsamples[dst as usize].right = (*d8.offset(src as isize * 2 + 1) as c_int).wrapping_mul(intVolume);
            i = i.wrapping_add(1);
        }
    } else if s_channels_ == 1 && width == 1 {
        intVolume = intVolume.wrapping_mul(256);

        let mut i: c_int = 0;
        loop {
            src = c_ftoi(i as f32 * scale);
            if src >= samples {
                break;
            }
            dst = s_rawend & (MAX_RAW_SAMPLES - 1);
            s_rawend = s_rawend.wrapping_add(1);
            s_rawsamples[dst as usize].left = ((*data.offset(src as isize) as c_int) - 128).wrapping_mul(intVolume);
            s_rawsamples[dst as usize].right = ((*data.offset(src as isize) as c_int) - 128).wrapping_mul(intVolume);
            i = i.wrapping_add(1);
        }
    }

    if s_rawend > s_soundtime.wrapping_add(MAX_RAW_SAMPLES) {
        Com_DPrintf(c!("S_RawSamples: overflowed %i > %i\n"), s_rawend, s_soundtime);
    }
}

//=============================================================================

/// let the sound system know where an entity currently is
#[no_mangle]
pub unsafe extern "C" fn S_UpdateEntityPosition(entityNum: c_int, origin: *const f32) {
    if entityNum < 0 || entityNum > MAX_GENTITIES {
        Com_Error(ERR_DROP as c_int, c!("S_UpdateEntityPosition: bad entitynum %i"), entityNum);
    }
    // the C writes one past loopSounds for MAX_GENTITIES (see the module doc)
    let Some(l) = loop_sound(entityNum) else { return };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
}

/// Change the volumes of all the playing sounds for changes in their
/// positions
#[no_mangle]
pub unsafe extern "C" fn S_Respatialize(entityNum: c_int, head: *const f32, axis: *mut vec3_t, _inwater: c_int) {
    let mut origin: vec3_t = [0.0; 3];

    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    listener_number = entityNum;
    VectorCopy(&*(head as *const vec3_t), &mut *addr_of_mut!(listener_origin));
    VectorCopy(&*axis, &mut listener_axis[0]);
    VectorCopy(&*axis.add(1), &mut listener_axis[1]);
    VectorCopy(&*axis.add(2), &mut listener_axis[2]);

    // update spatialization for dynamic sounds
    let mut ch = addr_of_mut!(s_channels) as *mut channel_t;
    for _ in 0..MAX_CHANNELS {
        if (*ch).thesfx.is_null() {
            ch = ch.add(1);
            continue;
        }
        // anything coming from the view entity will always be full volume
        if (*ch).entnum == listener_number {
            (*ch).leftvol = (*ch).master_vol;
            (*ch).rightvol = (*ch).master_vol;
        } else {
            if (*ch).fixed_origin != 0 {
                VectorCopy(&(*ch).origin, &mut origin);
            } else {
                // the C reads past loopSounds for MAX_GENTITIES (see the module doc)
                origin = loop_sound((*ch).entnum).map(|l| l.origin).unwrap_or([0.0; 3]);
            }

            S_SpatializeOrigin(origin.as_mut_ptr(), (*ch).master_vol, &mut (*ch).leftvol, &mut (*ch).rightvol);
        }
        ch = ch.add(1);
    }

    // add loopsounds
    S_AddLoopSounds();
}

/// Returns qtrue if any new sounds were started since the last mix
#[no_mangle]
pub unsafe extern "C" fn S_ScanChannelStarts() -> c_int {
    let mut newSamples: c_int = 0;
    let mut ch = addr_of_mut!(s_channels) as *mut channel_t;

    for _ in 0..MAX_CHANNELS {
        if (*ch).thesfx.is_null() {
            ch = ch.add(1);
            continue;
        }
        // if this channel was just started this frame,
        // set the sample count to it begins mixing
        // into the very first sample
        if (*ch).startSample == START_SAMPLE_IMMEDIATE {
            (*ch).startSample = s_paintedtime;
            newSamples = 1;
            ch = ch.add(1);
            continue;
        }

        // if it is completely finished by now, clear it
        if (*ch).startSample.wrapping_add((*(*ch).thesfx).soundLength) <= s_paintedtime {
            S_ChannelFree(ch);
        }
        ch = ch.add(1);
    }
    newSamples
}

/// Called once each time through the main loop
#[no_mangle]
pub unsafe extern "C" fn S_Update() {
    if s_soundStarted == 0 || s_soundMuted != 0 {
        Com_DPrintf(c!("not started or muted\n"));
        return;
    }

    //
    // debugging output
    //
    if (*s_show).integer == 2 {
        let mut total: c_int = 0;
        for i in 0..MAX_CHANNELS as usize {
            let ch = &s_channels[i];
            if !ch.thesfx.is_null() && (ch.leftvol != 0 || ch.rightvol != 0) {
                // the C passes ints to %f (see the module doc)
                Com_Printf(
                    c!("%f %f %s\n"),
                    ch.leftvol as f64,
                    ch.rightvol as f64,
                    (*ch.thesfx).soundName.as_ptr(),
                );
                total += 1;
            }
        }

        Com_Printf(c!("----(%i)---- painted: %i\n"), total, s_paintedtime);
    }

    // add raw data from streamed samples
    S_UpdateBackgroundTrack();

    // mix some sound
    S_Update_();
}

pub static mut buffers: c_int = 0;
pub static mut oldsamplepos: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn S_GetSoundtime() {
    let fullsamples: c_int = dma.samples / dma.channels;

    // it is possible to miscount buffers if it has wrapped twice between
    // calls to S_Update.  Oh well.
    let samplepos = SNDDMA_GetDMAPos();
    if samplepos < oldsamplepos {
        buffers = buffers.wrapping_add(1); // buffer wrapped

        if s_paintedtime > 0x40000000 {
            // time to chop things off to avoid 32 bit limits
            buffers = 0;
            s_paintedtime = fullsamples;
            S_StopAllSounds();
        }
    }
    oldsamplepos = samplepos;

    s_soundtime = buffers.wrapping_mul(fullsamples).wrapping_add(samplepos / dma.channels);

    if dma.submission_chunk < 256 {
        s_paintedtime = c_ftoi(s_soundtime as f32 + (*s_mixPreStep).value * dma.speed as f32);
    } else {
        s_paintedtime = s_soundtime.wrapping_add(dma.submission_chunk);
    }
}

pub static mut lastTime: f32 = 0.0;
pub static mut ot: c_int = -1;

#[no_mangle]
pub unsafe extern "C" fn S_Update_() {
    let mut endtime: c_uint;
    let mut ma: f32;
    let op: f32;
    let thisTime: f32;
    let mut sane: f32;

    if s_soundStarted == 0 || s_soundMuted != 0 {
        return;
    }

    thisTime = Com_Milliseconds() as f32;

    // Updates s_soundtime
    S_GetSoundtime();

    if s_soundtime == ot {
        return;
    }
    ot = s_soundtime;

    // clear any sound effects that end before the current time,
    // and start any new sounds
    S_ScanChannelStarts();

    sane = thisTime - lastTime;
    if sane < 11.0 {
        sane = 11.0; // 85hz
    }

    ma = (*s_mixahead).value * dma.speed as f32;
    op = ((*s_mixPreStep).value as f64 + (sane * dma.speed as f32) as f64 * 0.01) as f32;

    if op < ma {
        ma = op;
    }

    // mix ahead of current position
    endtime = c_ftou(s_soundtime as f32 + ma);

    // mix to an even submission block size
    endtime = endtime.wrapping_add(dma.submission_chunk as c_uint).wrapping_sub(1)
        & !((dma.submission_chunk as c_uint).wrapping_sub(1));

    // never mix more than the complete buffer
    let samps: c_int = dma.samples >> (dma.channels - 1);
    if endtime.wrapping_sub(s_soundtime as c_uint) > samps as c_uint {
        endtime = (s_soundtime as c_uint).wrapping_add(samps as c_uint);
    }

    SNDDMA_BeginPainting();

    S_PaintChannels(endtime as c_int);

    SNDDMA_Submit();

    lastTime = thisTime;
}

/*
===============================================================================

console functions

===============================================================================
*/

#[no_mangle]
pub unsafe extern "C" fn S_Play_f() {
    let mut name = [0 as c_char; 256];

    let mut i: c_int = 1;
    while i < Cmd_Argc() {
        if Q_strrchr(Cmd_Argv(i), b'.' as c_int).is_null() {
            Com_sprintf(name.as_mut_ptr(), name.len() as c_int, c!("%s.wav"), Cmd_Argv(1));
        } else {
            Q_strncpyz(name.as_mut_ptr(), Cmd_Argv(i), name.len() as c_int);
        }
        let h = S_RegisterSound(name.as_ptr(), 0);
        if h != 0 {
            S_StartLocalSound(h, CHAN_LOCAL_SOUND as c_int);
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_Music_f() {
    let c = Cmd_Argc();

    if c == 2 {
        S_StartBackgroundTrack(Cmd_Argv(1), Cmd_Argv(1));
        s_backgroundLoop[0] = 0;
    } else if c == 3 {
        S_StartBackgroundTrack(Cmd_Argv(1), Cmd_Argv(2));
    } else {
        Com_Printf(c!("music <musicfile> [loopfile]\n"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_SoundList_f() {
    let types: [*const c_char; 4] = [c!("16bit"), c!("adpcm"), c!("daub4"), c!("mulaw")];
    let mem: [*const c_char; 2] = [c!("paged out"), c!("resident ")];

    let mut total: c_int = 0;
    for i in 0..s_numSfx.max(0) as usize {
        let sfx = &s_knownSfx[i];
        let size = sfx.soundLength;
        total = total.wrapping_add(size);
        Com_Printf(
            c!("%6i[%s] : %s[%s]\n"),
            size,
            types[sfx.soundCompressionMethod as usize],
            sfx.soundName.as_ptr(),
            mem[sfx.inMemory as usize],
        );
    }
    Com_Printf(c!("Total resident: %i\n"), total);
    S_DisplayFreeMemory();
}

/*
===============================================================================

background music functions

===============================================================================
*/

#[no_mangle]
pub unsafe extern "C" fn FGetLittleLong(f: fileHandle_t) -> c_int {
    let mut v: c_int = 0;
    FS_Read(addr_of_mut!(v) as *mut c_void, size_of::<c_int>() as c_int, f);
    LittleLong(v)
}

#[no_mangle]
pub unsafe extern "C" fn FGetLittleShort(f: fileHandle_t) -> c_int {
    let mut v: i16 = 0;
    FS_Read(addr_of_mut!(v) as *mut c_void, size_of::<i16>() as c_int, f);
    LittleShort(v) as c_int
}

/// returns the length of the data in the chunk, or 0 if not found
#[no_mangle]
pub unsafe extern "C" fn S_FindWavChunk(f: fileHandle_t, chunk: *mut c_char) -> c_int {
    let mut name = [0 as c_char; 5];

    name[4] = 0;
    let r = FS_Read(name.as_mut_ptr() as *mut c_void, 4, f);
    if r != 4 {
        return 0;
    }
    let mut len = FGetLittleLong(f);
    if !(0..=0xfffffff).contains(&len) {
        return 0;
    }
    len = (len + 1) & !1; // pad to word boundary
    //	s_nextWavChunk += len + 8;

    if strcmp(name.as_ptr(), chunk) != 0 {
        return 0;
    }

    len
}

#[no_mangle]
pub unsafe extern "C" fn S_StopBackgroundTrack() {
    if s_backgroundFile == 0 {
        return;
    }
    Sys_EndStreamedFile(s_backgroundFile);
    FS_FCloseFile(s_backgroundFile);
    s_backgroundFile = 0;
    s_rawend = 0;
}

#[no_mangle]
pub unsafe extern "C" fn S_StartBackgroundTrack(mut intro: *const c_char, mut loop_: *const c_char) {
    let mut dump = [0 as c_char; 16];
    let mut name = [0 as c_char; MAX_QPATH as usize];

    if intro.is_null() {
        intro = c!("");
    }
    if loop_.is_null() || *loop_ == 0 {
        loop_ = intro;
    }
    Com_DPrintf(c!("S_StartBackgroundTrack( %s, %s )\n"), intro, loop_);

    Q_strncpyz(name.as_mut_ptr(), intro, name.len() as c_int - 4);
    COM_DefaultExtension(name.as_mut_ptr(), name.len() as c_int, c!(".wav"));

    if *intro == 0 {
        return;
    }

    Q_strncpyz(addr_of_mut!(s_backgroundLoop) as *mut c_char, loop_, MAX_QPATH);

    // close the background track, but DON'T reset s_rawend
    // if restarting the same back ground track
    if s_backgroundFile != 0 {
        Sys_EndStreamedFile(s_backgroundFile);
        FS_FCloseFile(s_backgroundFile);
        s_backgroundFile = 0;
    }

    //
    // open up a wav file and get all the info
    //
    FS_FOpenFileRead(name.as_ptr(), addr_of_mut!(s_backgroundFile), 1);
    if s_backgroundFile == 0 {
        Com_Printf(c!("^3WARNING: couldn't open music file %s\n"), name.as_ptr());
        return;
    }

    // skip the riff wav header

    FS_Read(dump.as_mut_ptr() as *mut c_void, 12, s_backgroundFile);

    if S_FindWavChunk(s_backgroundFile, crate::cs!("fmt ")) == 0 {
        Com_Printf(c!("No fmt chunk in %s\n"), name.as_ptr());
        FS_FCloseFile(s_backgroundFile);
        s_backgroundFile = 0;
        return;
    }

    // save name for soundinfo
    s_backgroundInfo.format = FGetLittleShort(s_backgroundFile);
    s_backgroundInfo.channels = FGetLittleShort(s_backgroundFile);
    s_backgroundInfo.rate = FGetLittleLong(s_backgroundFile);
    FGetLittleLong(s_backgroundFile);
    FGetLittleShort(s_backgroundFile);
    s_backgroundInfo.width = FGetLittleShort(s_backgroundFile) / 8;

    if s_backgroundInfo.format != WAV_FORMAT_PCM {
        FS_FCloseFile(s_backgroundFile);
        s_backgroundFile = 0;
        Com_Printf(c!("Not a microsoft PCM format wav: %s\n"), name.as_ptr());
        return;
    }

    if s_backgroundInfo.channels != 2 || s_backgroundInfo.rate != 22050 {
        Com_Printf(c!("^3WARNING: music file %s is not 22k stereo\n"), name.as_ptr());
    }

    let len = S_FindWavChunk(s_backgroundFile, crate::cs!("data"));
    // the C divides by zero for a frame of 0 bytes (see the module doc)
    let frame = s_backgroundInfo.width.wrapping_mul(s_backgroundInfo.channels);
    if len == 0 || frame == 0 {
        FS_FCloseFile(s_backgroundFile);
        s_backgroundFile = 0;
        Com_Printf(c!("No data chunk in %s\n"), name.as_ptr());
        return;
    }

    s_backgroundInfo.samples = len / frame;

    s_backgroundSamples = s_backgroundInfo.samples;

    //
    // start the background streaming
    //
    Sys_BeginStreamedFile(s_backgroundFile, 0x10000);
}

pub static mut musicVolume: f32 = 0.5;

#[no_mangle]
pub unsafe extern "C" fn S_UpdateBackgroundTrack() {
    let mut bufferSamples: c_int;
    let mut fileSamples: c_int;
    let mut raw = [0u8; 30000]; // just enough to fit in a mac stack frame
    let mut fileBytes: c_int;
    let mut r: c_int;

    if s_backgroundFile == 0 {
        return;
    }

    // graeme see if this is OK
    musicVolume = (musicVolume + (*s_musicVolume).value * 2.0) / 4.0;

    // don't bother playing anything if musicvolume is 0
    if musicVolume <= 0.0 {
        return;
    }

    // see how many samples should be copied into the raw buffer
    if s_rawend < s_soundtime {
        s_rawend = s_soundtime;
    }

    while s_rawend < s_soundtime.wrapping_add(MAX_RAW_SAMPLES) {
        bufferSamples = MAX_RAW_SAMPLES - (s_rawend.wrapping_sub(s_soundtime));

        // decide how much data needs to be read from the file
        fileSamples = bufferSamples.wrapping_mul(s_backgroundInfo.rate) / dma.speed;

        // don't try and read past the end of the file
        if fileSamples > s_backgroundSamples {
            fileSamples = s_backgroundSamples;
        }

        // our max buffer size
        let frame = s_backgroundInfo.width.wrapping_mul(s_backgroundInfo.channels);
        fileBytes = fileSamples.wrapping_mul(frame);
        if fileBytes as isize as usize > raw.len() {
            fileBytes = raw.len() as c_int;
            fileSamples = fileBytes / frame;
        }

        r = Sys_StreamedRead(raw.as_mut_ptr() as *mut c_void, 1, fileBytes, s_backgroundFile);
        if r != fileBytes {
            Com_Printf(c!("StreamedRead failure on music track\n"));
            S_StopBackgroundTrack();
            return;
        }

        // byte swap if needed
        S_ByteSwapRawSamples(fileSamples, s_backgroundInfo.width, s_backgroundInfo.channels, raw.as_ptr());

        // add to raw buffer
        S_RawSamples(
            fileSamples,
            s_backgroundInfo.rate,
            s_backgroundInfo.width,
            s_backgroundInfo.channels,
            raw.as_ptr(),
            musicVolume,
        );

        s_backgroundSamples -= fileSamples;
        if s_backgroundSamples == 0 {
            // loop
            if s_backgroundLoop[0] != 0 {
                Sys_EndStreamedFile(s_backgroundFile);
                FS_FCloseFile(s_backgroundFile);
                s_backgroundFile = 0;
                S_StartBackgroundTrack(
                    addr_of!(s_backgroundLoop) as *const c_char,
                    addr_of!(s_backgroundLoop) as *const c_char,
                );
                if s_backgroundFile == 0 {
                    return; // loop failed to restart
                }
            } else {
                s_backgroundFile = 0;
                return;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_FreeOldestSound() {
    let mut oldest = Com_Milliseconds();
    let mut used: usize = 0;

    for i in 1..s_numSfx.max(0) as usize {
        let sfx = &s_knownSfx[i];
        if sfx.inMemory != 0 && sfx.lastTimeUsed < oldest {
            used = i;
            oldest = sfx.lastTimeUsed;
        }
    }

    let sfx = addr_of_mut!(s_knownSfx[used]);

    Com_DPrintf(c!("S_FreeOldestSound: freeing sound %s\n"), (*sfx).soundName.as_ptr());

    let mut buffer = (*sfx).soundData;
    while !buffer.is_null() {
        let nbuffer = (*buffer).next;
        SND_free(buffer);
        buffer = nbuffer;
    }
    (*sfx).inMemory = 0;
    (*sfx).soundData = null_mut();
}
