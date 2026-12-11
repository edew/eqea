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

use q3shared::com_err;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::mem::size_of;

use crate::shared::*;
use crate::snd_mem::{SND_free, SND_setup, S_DisplayFreeMemory, S_LoadSound, SndMem};
use crate::snd_mix::S_PaintChannels;
use q3shared::index::Idx;

//int			s_nextWavChunk;

// =======================================================================
// Internal sound data & structures
// =======================================================================

// only begin attenuating sound volumes when outside the FULLVOLUME range
const SOUND_FULLVOLUME: c_int = 80;

const SOUND_ATTENUATE: f32 = 0.0008f32;

const ZERO_CHANNEL: channel_t = unsafe { std::mem::zeroed() };

// MAX_SFX may be larger than MAX_SOUNDS because
// of custom player sounds
pub const MAX_SFX: usize = 4096;
const ZERO_SFX: sfx_t = unsafe { std::mem::zeroed() };

pub const LOOP_HASH: usize = 128;

pub static s_volume: CvarCell = CvarCell::new();
pub static s_testsound: CvarCell = CvarCell::new();
pub static s_khz: CvarCell = CvarCell::new();
pub static s_show: CvarCell = CvarCell::new();
pub static s_mixahead: CvarCell = CvarCell::new();
pub static s_mixPreStep: CvarCell = CvarCell::new();
pub static s_musicVolume: CvarCell = CvarCell::new();
pub static s_separation: CvarCell = CvarCell::new();
pub static s_doppler: CvarCell = CvarCell::new();

const ZERO_LOOP: loopSound_t = unsafe { std::mem::zeroed() };

/// snd_dma.c's, snd_mix.c's and snd_mem.c's globals
pub struct Sound {
    /// the device's ring, as SNDDMA_Init set it up (the device's audio
    /// thread keeps its own copy of what it reads)
    pub dma: dma_t,
    pub s_backgroundFile: fileHandle_t,
    pub s_backgroundInfo: wavinfo_t,
    pub s_backgroundSamples: c_int,
    pub s_backgroundLoop: [c_char; MAX_QPATH as usize],
    pub s_channels: [channel_t; MAX_CHANNELS as usize],
    pub loop_channels: [channel_t; MAX_CHANNELS as usize],
    pub numLoopChannels: c_int,
    pub s_soundStarted: c_int,
    pub s_soundMuted: c_int,
    pub listener_number: c_int,
    pub listener_origin: vec3_t,
    pub listener_axis: [vec3_t; 3],
    /// sample PAIRS
    pub s_soundtime: c_int,
    /// sample PAIRS
    pub s_paintedtime: c_int,
    pub s_knownSfx: [sfx_t; MAX_SFX],
    pub s_numSfx: c_int,
    pub sfxHash: [Idx; LOOP_HASH],
    pub loopSounds: [loopSound_t; MAX_GENTITIES as usize],
    /// the free channels of s_channels, a stack (the C chains them through
    /// the channels themselves)
    pub freelist: Vec<u8>,
    pub s_rawend: c_int,
    pub s_rawsamples: [portable_samplepair_t; MAX_RAW_SAMPLES as usize],
    pub loopFrame: c_int,
    /// S_GetSoundtime's statics
    pub buffers: c_int,
    pub oldsamplepos: c_int,
    /// S_Update_'s statics
    pub lastTime: f32,
    pub ot: c_int,
    /// S_UpdateBackgroundTrack's
    pub musicVolume: f32,
    /// snd_mix.c's
    pub paintbuffer: [portable_samplepair_t; PAINTBUFFER_SIZE as usize],
    pub snd_vol: c_int,
    /// snd_mem.c's chunk pool
    pub mem: SndMem,
}

pub static SOUND: Global<Sound> = Global::new(Sound {
    dma: dma_t { channels: 0, samples: 0, submission_chunk: 0, samplebits: 0, speed: 0, buffer: null_mut() },
    s_backgroundFile: 0,
    s_backgroundInfo: wavinfo_t { format: 0, rate: 0, width: 0, channels: 0, samples: 0, dataofs: 0 },
    s_backgroundSamples: 0,
    s_backgroundLoop: [0; MAX_QPATH as usize],
    s_channels: [ZERO_CHANNEL; MAX_CHANNELS as usize],
    loop_channels: [ZERO_CHANNEL; MAX_CHANNELS as usize],
    numLoopChannels: 0,
    s_soundStarted: 0,
    s_soundMuted: 0,
    listener_number: 0,
    listener_origin: [0.0; 3],
    listener_axis: [[0.0; 3]; 3],
    s_soundtime: 0,
    s_paintedtime: 0,
    s_knownSfx: [ZERO_SFX; MAX_SFX],
    s_numSfx: 0,
    sfxHash: [Idx::NONE; LOOP_HASH],
    loopSounds: [ZERO_LOOP; MAX_GENTITIES as usize],
    freelist: Vec::new(),
    s_rawend: 0,
    s_rawsamples: [portable_samplepair_t { left: 0, right: 0 }; MAX_RAW_SAMPLES as usize],
    loopFrame: 0,
    buffers: 0,
    oldsamplepos: 0,
    lastTime: 0.0,
    ot: -1,
    musicVolume: 0.5,
    paintbuffer: [portable_samplepair_t { left: 0, right: 0 }; PAINTBUFFER_SIZE as usize],
    snd_vol: 0,
    mem: SndMem::new(),
});

/// The raw samples start now (s_rawend = s_soundtime): a cinematic's
/// first sound
pub unsafe fn S_RawSamplesStartNow() {
    let snd = SOUND.get();
    snd.s_rawend = snd.s_soundtime;
}

/// loopSounds[entityNum], None outside the array (see the module doc)
#[inline]
unsafe fn loop_sound<'a>(snd: &mut Sound, entityNum: c_int) -> Option<&'a mut loopSound_t> {
    if (0..MAX_GENTITIES).contains(&entityNum) {
        // a reference beside snd, as the C's pointer into loopSounds
        Some(&mut *addr_of_mut!(snd.loopSounds[entityNum as usize]))
    } else {
        None
    }
}

// ====================================================================
// User-setable variables
// ====================================================================

pub unsafe fn S_SoundInfo_f() -> ComResult<()> {
    sound_info_f(SOUND.get());
    Ok(())
}

unsafe fn sound_info_f(snd: &mut Sound) {
    com_printf!(c!("----- Sound Info -----\n"));
    if snd.s_soundStarted == 0 {
        com_printf!(c!("sound system not started\n"));
    } else {
        if snd.s_soundMuted != 0 {
            com_printf!(c!("sound system is muted\n"));
        }

        com_printf!(c!("%5d stereo\n"), snd.dma.channels - 1);
        com_printf!(c!("%5d samples\n"), snd.dma.samples);
        com_printf!(c!("%5d samplebits\n"), snd.dma.samplebits);
        com_printf!(c!("%5d submission_chunk\n"), snd.dma.submission_chunk);
        com_printf!(c!("%5d speed\n"), snd.dma.speed);
        com_printf!(c!("0x%x dma buffer\n"), snd.dma.buffer as usize as c_uint);
        if snd.s_backgroundFile != 0 {
            com_printf!(c!("Background file: %s\n"), snd.s_backgroundLoop.as_ptr());
        } else {
            com_printf!(c!("No background file.\n"));
        }
    }
    com_printf!(c!("----------------------\n"));
}

pub unsafe fn S_Init() -> ComResult<()> {
    init(SOUND.get())
}

unsafe fn init(snd: &mut Sound) -> ComResult<()> {
    com_printf!(c!("\n------- sound initialization -------\n"));

    s_volume.set(CvarRef::from_ptr(Cvar_Get(c!("s_volume"), c!("0.8"), CVAR_ARCHIVE as c_int)?));
    s_musicVolume.set(CvarRef::from_ptr(Cvar_Get(c!("s_musicvolume"), c!("0.25"), CVAR_ARCHIVE as c_int)?));
    s_separation.set(CvarRef::from_ptr(Cvar_Get(c!("s_separation"), c!("0.5"), CVAR_ARCHIVE as c_int)?));
    s_doppler.set(CvarRef::from_ptr(Cvar_Get(c!("s_doppler"), c!("1"), CVAR_ARCHIVE as c_int)?));
    s_khz.set(CvarRef::from_ptr(Cvar_Get(c!("s_khz"), c!("22"), CVAR_ARCHIVE as c_int)?));
    s_mixahead.set(CvarRef::from_ptr(Cvar_Get(c!("s_mixahead"), c!("0.2"), CVAR_ARCHIVE as c_int)?));

    s_mixPreStep.set(CvarRef::from_ptr(Cvar_Get(c!("s_mixPreStep"), c!("0.05"), CVAR_ARCHIVE as c_int)?));
    s_show.set(CvarRef::from_ptr(Cvar_Get(c!("s_show"), c!("0"), CVAR_CHEAT as c_int)?));
    s_testsound.set(CvarRef::from_ptr(Cvar_Get(c!("s_testsound"), c!("0"), CVAR_CHEAT as c_int)?));

    let cv = Cvar_Get(c!("s_initsound"), c!("1"), 0)?;
    if (*cv).integer == 0 {
        com_printf!(c!("not initializing.\n"));
        com_printf!(c!("------------------------------------\n"));
        return Ok(());
    }

    cmd_add_command(c!("play"), Some(S_Play_f));
    cmd_add_command(c!("music"), Some(S_Music_f));
    cmd_add_command(c!("s_list"), Some(S_SoundList_f));
    cmd_add_command(c!("s_info"), Some(S_SoundInfo_f));
    cmd_add_command(c!("s_stop"), Some(S_StopAllSounds));

    let r = SNDDMA_Init(&mut snd.dma);
    com_printf!(c!("------------------------------------\n"));

    if r != 0 {
        snd.s_soundStarted = 1;
        snd.s_soundMuted = 1;
        //		snd.s_numSfx = 0;

        snd.sfxHash = [Idx::NONE; LOOP_HASH];

        snd.s_soundtime = 0;
        snd.s_paintedtime = 0;

        stop_all_sounds(snd)?;

        sound_info_f(snd);
    }
    Ok(())
}

pub fn S_ChannelFree(snd: &mut Sound, v: usize) {
    snd.s_channels[v].thesfx = Idx::NONE;
    snd.freelist.push(v as u8);
}

pub unsafe fn S_ChannelMalloc(snd: &mut Sound) -> Option<usize> {
    let v = snd.freelist.pop()? as usize;
    snd.s_channels[v].allocTime = Com_Milliseconds();
    Some(v)
}

pub unsafe fn S_ChannelSetup(snd: &mut Sound) {
    // clear all the sounds so they don't
    // SAFETY: channel_t is integers, floats and an index (none)
    snd.s_channels = std::mem::zeroed();
    // the C's chain hands out the last channel first
    snd.freelist = (0..MAX_CHANNELS as u8).collect();
    com_dprintf!(c!("Channel memory manager started\n"));
}

// =======================================================================
// Shutdown sound engine
// =======================================================================

pub unsafe fn S_Shutdown() {
    shutdown(SOUND.get())
}

unsafe fn shutdown(snd: &mut Sound) {
    if snd.s_soundStarted == 0 {
        return;
    }

    SNDDMA_Shutdown(&mut snd.dma);

    snd.s_soundStarted = 0;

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
pub unsafe fn S_FindName(snd: &mut Sound, name: *const c_char) -> ComResult<usize> {
    if name.is_null() {
        return com_err!(ERR_FATAL as c_int, c!("S_FindName: NULL\n"));
    }
    if *name == 0 {
        return com_err!(ERR_FATAL as c_int, c!("S_FindName: empty name\n"));
    }

    if strlen(name) >= MAX_QPATH as usize {
        return com_err!(ERR_FATAL as c_int, c!("Sound name too long: %s"), name);
    }

    let hash = S_HashSFXName(name);

    let mut sfx = snd.sfxHash[hash as usize];
    // see if already loaded
    while let Some(i) = sfx.get() {
        if Q_stricmp(snd.s_knownSfx[i].soundName.as_ptr(), name) == 0 {
            return Ok(i);
        }
        sfx = snd.s_knownSfx[i].next;
    }

    // find a free sfx
    let mut i: c_int = 0;
    while i < snd.s_numSfx {
        if snd.s_knownSfx[i as usize].soundName[0] == 0 {
            break;
        }
        i += 1;
    }

    if i == snd.s_numSfx {
        if snd.s_numSfx == MAX_SFX as c_int {
            return com_err!(ERR_FATAL as c_int, c!("S_FindName: out of sfx_t"));
        }
        snd.s_numSfx += 1;
    }

    let i = i as usize;
    snd.s_knownSfx[i] = ZERO_SFX;
    strcpy(snd.s_knownSfx[i].soundName.as_mut_ptr(), name);

    snd.s_knownSfx[i].next = snd.sfxHash[hash as usize];
    snd.sfxHash[hash as usize] = Idx::some(i);

    Ok(i)
}

/// Disables sounds until the next S_BeginRegistration. This is called when
/// the hunk is cleared and the sounds are no longer valid.
pub unsafe fn S_DisableSounds() -> ComResult<()> {
    disable_sounds(SOUND.get())
}

unsafe fn disable_sounds(snd: &mut Sound) -> ComResult<()> {
    stop_all_sounds(snd)?;
    snd.s_soundMuted = 1;
    Ok(())
}

pub unsafe fn S_BeginRegistration() -> ComResult<()> {
    begin_registration(SOUND.get())
}

unsafe fn begin_registration(snd: &mut Sound) -> ComResult<()> {
    snd.s_soundMuted = 0; // we can play again

    if snd.s_numSfx == 0 {
        SND_setup(&mut snd.mem)?;

        snd.s_numSfx = 0;
        Com_Memset(addr_of_mut!(snd.s_knownSfx) as *mut c_void, 0, size_of::<[sfx_t; MAX_SFX]>());
        snd.sfxHash = [Idx::NONE; LOOP_HASH];

        register_sound(snd, c!("sound/feedback/hit.wav"), 0)?; // changed to a sound in baseq3
    }
    Ok(())
}

/// Creates a default buzz sound if the file can't be loaded
pub unsafe fn S_RegisterSound(name: *const c_char, _compressed: c_int) -> ComResult<sfxHandle_t> {
    Ok(register_sound(SOUND.get(), name, _compressed)?)
}

unsafe fn register_sound(snd: &mut Sound, name: *const c_char, _compressed: c_int) -> ComResult<sfxHandle_t> {
    // the C sets `compressed = qfalse` here and never reads it again
    if snd.s_soundStarted == 0 {
        return Ok(0);
    }

    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(c!("Sound name exceeds MAX_QPATH\n"));
        return Ok(0);
    }

    let sfx = S_FindName(snd, name)?;
    if snd.s_knownSfx[sfx].soundData.is_some() {
        if snd.s_knownSfx[sfx].defaultSound != 0 {
            com_printf!(c!("^3WARNING: could not find %s - using default\n"), snd.s_knownSfx[sfx].soundName.as_ptr());
            return Ok(0);
        }
        return Ok(sfx as sfxHandle_t);
    }

    snd.s_knownSfx[sfx].inMemory = 0;
    snd.s_knownSfx[sfx].soundCompressed = QFALSE as qboolean;

    S_memoryLoad(snd, sfx)?;

    if snd.s_knownSfx[sfx].defaultSound != 0 {
        com_printf!(c!("^3WARNING: could not find %s - using default\n"), snd.s_knownSfx[sfx].soundName.as_ptr());
        return Ok(0);
    }

    Ok(sfx as sfxHandle_t)
}

pub unsafe fn S_memoryLoad(snd: &mut Sound, sfx: usize) -> ComResult<()> {
    // load the sound file
    if S_LoadSound(snd, sfx)? == 0 {
        //		Com_Printf( S_COLOR_YELLOW "WARNING: couldn't load sound: %s\n", sfx->soundName );
        snd.s_knownSfx[sfx].defaultSound = 1;
    }
    snd.s_knownSfx[sfx].inMemory = 1;
    Ok(())
}

//=============================================================================

/// Used for spatializing s_channels
pub unsafe fn S_SpatializeOrigin(
    snd: &mut Sound,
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
    VectorSubtract(&*(origin as *const vec3_t), &*addr_of!(snd.listener_origin), &mut source_vec);

    dist = VectorNormalize(source_vec.as_mut_ptr());
    dist -= SOUND_FULLVOLUME as f32;
    if dist < 0.0 {
        dist = 0.0; // close enough to be at full volume
    }
    dist *= dist_mult; // different attenuation levels

    VectorRotate(source_vec.as_ptr(), addr_of!(snd.listener_axis) as *const _, vec.as_mut_ptr());

    dot = -vec[1];

    if snd.dma.channels == 1 {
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
pub unsafe fn S_StartSound(
    origin: *mut f32,
    entityNum: c_int,
    entchannel: c_int,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    start_sound(SOUND.get(), origin, entityNum, entchannel, sfxHandle)
}

unsafe fn start_sound(
    snd: &mut Sound,
    origin: *mut f32,
    entityNum: c_int,
    entchannel: c_int,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    let mut ch: *mut channel_t;
    let mut oldest: c_int;
    let mut chosen: c_int;

    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    if origin.is_null() && (entityNum < 0 || entityNum > MAX_GENTITIES) {
        return com_err!(ERR_DROP as c_int, c!("S_StartSound: bad entitynum %i"), entityNum);
    }

    if sfxHandle < 0 || sfxHandle >= snd.s_numSfx {
        com_printf!(c!("^3"), sfxHandle);
        return Ok(());
    }

    let sfx = sfxHandle as usize;

    if snd.s_knownSfx[sfx].inMemory == 0 {
        S_memoryLoad(snd, sfx)?;
    }

    if s_show.get().integer() == 1 {
        com_printf!(c!("%i : %s\n"), snd.s_paintedtime, snd.s_knownSfx[sfx].soundName.as_ptr());
    }

    let time = Com_Milliseconds();

    //	Com_Printf("playing %s\n", sfx->soundName);
    // pick a channel to play on

    let mut allowed: c_int = 4;
    if entityNum == snd.listener_number {
        allowed = 8;
    }

    let base = addr_of_mut!(snd.s_channels) as *mut channel_t;
    let mut inplay: c_int = 0;
    for i in 0..MAX_CHANNELS {
        // the C's ch[i] with ch at snd.s_channels+i: snd.s_channels[2i], which runs
        // past the array (see the module doc)
        let k = 2 * i;
        if k >= MAX_CHANNELS {
            break;
        }
        let c = &*base.add(k as usize);
        if c.entnum == entityNum && c.thesfx == Idx::some(sfx) {
            if time.wrapping_sub(c.allocTime) < 50 {
                //				if (Cvar_VariableValue( "cg_showmiss" )) {
                //					Com_Printf("double sound start\n");
                //				}
                return Ok(());
            }
            inplay += 1;
        }
    }

    if inplay > allowed {
        return Ok(());
    }

    snd.s_knownSfx[sfx].lastTimeUsed = time;

    if let Some(free) = S_ChannelMalloc(snd) {
        // entityNum, entchannel
        ch = base.add(free);
    } else {
        ch = base;

        oldest = snd.s_knownSfx[sfx].lastTimeUsed;
        chosen = -1;
        for i in 0..MAX_CHANNELS {
            if (*ch).entnum != snd.listener_number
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
                if (*ch).entnum != snd.listener_number
                    && (*ch).allocTime < oldest
                    && (*ch).entchannel != CHAN_ANNOUNCER as c_int
                {
                    oldest = (*ch).allocTime;
                    chosen = i;
                }
                ch = ch.add(1);
            }
            if chosen == -1 {
                // the C reads the channel past the end of snd.s_channels here,
                // and on from it (see the module doc)
                com_printf!(c!("dropping sound\n"));
                return Ok(());
            }
        }
        ch = base.add(chosen as usize);
        (*ch).allocTime = snd.s_knownSfx[sfx].lastTimeUsed;
    }

    if !origin.is_null() {
        VectorCopy(&*(origin as *const vec3_t), &mut (*ch).origin);
        (*ch).fixed_origin = qtrue;
    } else {
        (*ch).fixed_origin = qfalse;
    }

    (*ch).master_vol = 127;
    (*ch).entnum = entityNum;
    (*ch).thesfx = Idx::some(sfx);
    (*ch).startSample = START_SAMPLE_IMMEDIATE;
    (*ch).entchannel = entchannel;
    (*ch).leftvol = (*ch).master_vol; // these will get calced at next spatialize
    (*ch).rightvol = (*ch).master_vol; // unless the game isn't running
    (*ch).doppler = qfalse;
    Ok(())
}

pub unsafe fn S_StartLocalSound(sfxHandle: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
    start_local_sound(SOUND.get(), sfxHandle, channelNum)
}

unsafe fn start_local_sound(snd: &mut Sound, sfxHandle: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    if sfxHandle < 0 || sfxHandle >= snd.s_numSfx {
        com_printf!(c!("^3"), sfxHandle);
        return Ok(());
    }

    start_sound(snd, null_mut(), snd.listener_number, channelNum, sfxHandle)?;
    Ok(())
}

/// If we are about to perform file access, clear the buffer so sound
/// doesn't stutter.
pub unsafe extern "C-unwind" fn S_ClearSoundBuffer() {
    clear_sound_buffer(SOUND.get())
}

unsafe fn clear_sound_buffer(snd: &mut Sound) {
    if snd.s_soundStarted == 0 {
        return;
    }

    // stop looping sounds
    Com_Memset(addr_of_mut!(snd.loopSounds) as *mut c_void, 0, MAX_GENTITIES as usize * size_of::<loopSound_t>());
    Com_Memset(addr_of_mut!(snd.loop_channels) as *mut c_void, 0, MAX_CHANNELS as usize * size_of::<channel_t>());
    snd.numLoopChannels = 0;

    S_ChannelSetup(snd);

    snd.s_rawend = 0;

    let clear: c_int = if snd.dma.samplebits == 8 { 0x80 } else { 0 };

    SNDDMA_BeginPainting();
    if !snd.dma.buffer.is_null() {
        // TTimo: due to a particular bug workaround in linux sound code,
        //   have to optionally use a custom C implementation of Com_Memset
        //   not affecting win32, we have #define Snd_Memset Com_Memset
        // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=371
        Snd_Memset(
            snd.dma.buffer as *mut c_void,
            clear,
            (snd.dma.samples.wrapping_mul(snd.dma.samplebits) / 8) as isize as usize,
        );
    }
    SNDDMA_Submit();
}

pub unsafe fn S_StopAllSounds() -> ComResult<()> {
    stop_all_sounds(SOUND.get())?;
    Ok(())
}

unsafe fn stop_all_sounds(snd: &mut Sound) -> ComResult<()> {
    if snd.s_soundStarted == 0 {
        return Ok(());
    }

    // stop the background music
    stop_background_track(snd)?;

    clear_sound_buffer(snd);
    Ok(())
}

/*
==============================================================

continuous looping sounds are added each frame

==============================================================
*/

pub unsafe fn S_StopLoopingSound(entityNum: c_int) {
    stop_looping_sound(SOUND.get(), entityNum);
}

unsafe fn stop_looping_sound(snd: &mut Sound, entityNum: c_int) {
    // the C writes outside snd.loopSounds here (see the module doc)
    let Some(l) = loop_sound(snd, entityNum) else { return };
    l.active = qfalse;
    //	snd.loopSounds[entityNum].sfx = 0;
    l.kill = qfalse;
}

pub unsafe fn S_ClearLoopingSounds(killall: c_int) {
    clear_looping_sounds(SOUND.get(), killall);
}

unsafe fn clear_looping_sounds(snd: &mut Sound, killall: c_int) {
    for i in 0..MAX_GENTITIES as usize {
        if killall != 0
            || snd.loopSounds[i].kill == qtrue
            || snd.loopSounds[i].sfx.get().is_some_and(|sfx| snd.s_knownSfx[sfx].soundLength == 0)
        {
            snd.loopSounds[i].kill = qfalse;
            stop_looping_sound(snd, i as c_int);
        }
    }
    snd.numLoopChannels = 0;
}

/// Called during entity generation for a frame. Include velocity in case I
/// get around to doing doppler...
pub unsafe fn S_AddLoopingSound(
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    add_looping_sound(SOUND.get(), entityNum, origin, velocity, sfxHandle)
}

unsafe fn add_looping_sound(
    snd: &mut Sound,
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    if sfxHandle < 0 || sfxHandle >= snd.s_numSfx {
        com_printf!(c!("^3"), sfxHandle);
        return Ok(());
    }

    let sfx = sfxHandle as usize;

    if snd.s_knownSfx[sfx].inMemory == 0 {
        S_memoryLoad(snd, sfx)?;
    }

    if snd.s_knownSfx[sfx].soundLength == 0 {
        return com_err!(ERR_DROP as c_int, c!("%s has length 0"), snd.s_knownSfx[sfx].soundName.as_ptr());
    }

    // the C writes outside snd.loopSounds here (see the module doc)
    let Some(l) = loop_sound(snd, entityNum) else { return Ok(()) };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
    VectorCopy(&*(velocity as *const vec3_t), &mut l.velocity);
    l.active = qtrue;
    l.kill = qtrue;
    l.doppler = qfalse;
    l.oldDopplerScale = 1.0;
    l.dopplerScale = 1.0;
    l.sfx = Idx::some(sfx);

    if s_doppler.get().integer() != 0 && VectorLengthSquared(&*(velocity as *const vec3_t)) as f64 > 0.0 {
        let mut out: vec3_t = [0.0; 3];
        let lena: f32;
        let lenb: f32;

        l.doppler = qtrue;
        let lo = loop_sound(snd, snd.listener_number).map(|x| x.origin).unwrap_or([0.0; 3]);
        lena = DistanceSquared(&lo, &l.origin);
        VectorAdd(&l.origin, &l.velocity, &mut out);
        lenb = DistanceSquared(&lo, &out);
        if l.framenum.wrapping_add(1) != (*crate::cl_main::CLIENT.as_ptr()).cls.framecount {
            l.oldDopplerScale = 1.0;
        } else {
            l.oldDopplerScale = l.dopplerScale;
        }
        l.dopplerScale = lenb / (lena * 100.0);
        if l.dopplerScale as f64 <= 1.0 {
            l.doppler = qfalse; // don't bother doing the math
        }
    }

    l.framenum = (*crate::cl_main::CLIENT.as_ptr()).cls.framecount;
    Ok(())
}

/// Called during entity generation for a frame. Include velocity in case I
/// get around to doing doppler...
pub unsafe fn S_AddRealLoopingSound(
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    add_real_looping_sound(SOUND.get(), entityNum, origin, velocity, sfxHandle)
}

unsafe fn add_real_looping_sound(
    snd: &mut Sound,
    entityNum: c_int,
    origin: *const f32,
    velocity: *const f32,
    sfxHandle: sfxHandle_t,
) -> ComResult<()> {
    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    if sfxHandle < 0 || sfxHandle >= snd.s_numSfx {
        com_printf!(c!("^3"), sfxHandle);
        return Ok(());
    }

    let sfx = sfxHandle as usize;

    if snd.s_knownSfx[sfx].inMemory == 0 {
        S_memoryLoad(snd, sfx)?;
    }

    if snd.s_knownSfx[sfx].soundLength == 0 {
        return com_err!(ERR_DROP as c_int, c!("%s has length 0"), snd.s_knownSfx[sfx].soundName.as_ptr());
    }
    // the C writes outside snd.loopSounds here (see the module doc)
    let Some(l) = loop_sound(snd, entityNum) else { return Ok(()) };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
    VectorCopy(&*(velocity as *const vec3_t), &mut l.velocity);
    l.sfx = Idx::some(sfx);
    l.active = qtrue;
    l.kill = qfalse;
    l.doppler = qfalse;
    Ok(())
}

/// Spatialize all of the looping sounds. All sounds are on the same cycle,
/// so any duplicates can just sum up the channel multipliers.
pub unsafe fn S_AddLoopSounds(snd: &mut Sound) {
    let mut left_total: c_int = 0;
    let mut right_total: c_int = 0;
    let mut left: c_int = 0;
    let mut right: c_int = 0;

    snd.numLoopChannels = 0;

    let time = Com_Milliseconds();

    snd.loopFrame = snd.loopFrame.wrapping_add(1);
    for i in 0..MAX_GENTITIES as usize {
        let loop_ = addr_of_mut!(snd.loopSounds[i]);
        if (*loop_).active == 0 || (*loop_).mergeFrame == snd.loopFrame {
            continue; // already merged into an earlier sound
        }

        if (*loop_).kill != 0 {
            S_SpatializeOrigin(snd, (*loop_).origin.as_mut_ptr(), 127, &mut left_total, &mut right_total);
        // 3d
        } else {
            S_SpatializeOrigin(snd, (*loop_).origin.as_mut_ptr(), 90, &mut left_total, &mut right_total);
            // sphere
        }

        if let Some(sfx) = (*loop_).sfx.get() {
            snd.s_knownSfx[sfx].lastTimeUsed = time;
        }

        for j in i + 1..MAX_GENTITIES as usize {
            let loop2 = addr_of_mut!(snd.loopSounds[j]);
            if (*loop2).active == 0 || (*loop2).doppler != 0 || (*loop2).sfx != (*loop_).sfx {
                continue;
            }
            (*loop2).mergeFrame = snd.loopFrame;

            if (*loop2).kill != 0 {
                S_SpatializeOrigin(snd, (*loop2).origin.as_mut_ptr(), 127, &mut left, &mut right);
            // 3d
            } else {
                S_SpatializeOrigin(snd, (*loop2).origin.as_mut_ptr(), 90, &mut left, &mut right);
                // sphere
            }

            if let Some(sfx) = (*loop2).sfx.get() {
                snd.s_knownSfx[sfx].lastTimeUsed = time;
            }
            left_total = left_total.wrapping_add(left);
            right_total = right_total.wrapping_add(right);
        }
        if left_total == 0 && right_total == 0 {
            continue; // not audible
        }

        // allocate a channel
        let ch = addr_of_mut!(snd.loop_channels[snd.numLoopChannels as usize]);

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
        snd.numLoopChannels += 1;
        if snd.numLoopChannels == MAX_CHANNELS {
            return;
        }
    }
}

//=============================================================================

/// If raw data has been loaded in little endien binary form, this must be
/// done. If raw data was calculated, as with ADPCM, this should not be
/// called.
pub unsafe fn S_ByteSwapRawSamples(mut samples: c_int, width: c_int, s_channels_: c_int, data: *const u8) {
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

/// Music streaming
pub unsafe fn S_RawSamples(
    samples: c_int,
    rate: c_int,
    width: c_int,
    s_channels_: c_int,
    data: *const u8,
    volume: f32,
) {
    raw_samples(SOUND.get(), samples, rate, width, s_channels_, data, volume)
}

unsafe fn raw_samples(
    snd: &mut Sound,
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

    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return;
    }

    intVolume = c_ftoi(256.0 * volume);

    if snd.s_rawend < snd.s_soundtime {
        com_dprintf!(c!("S_RawSamples: resetting minimum: %i < %i\n"), snd.s_rawend, snd.s_soundtime);
        snd.s_rawend = snd.s_soundtime;
    }

    scale = rate as f32 / snd.dma.speed as f32;

    //Com_Printf ("%i < %i < %i\n", snd.s_soundtime, snd.s_paintedtime, snd.s_rawend);
    let d16 = data as *const i16;
    let d8 = data as *const i8;
    if s_channels_ == 2 && width == 2 {
        if scale as f64 == 1.0 {
            // optimized case
            for i in 0..samples.max(0) as isize {
                dst = snd.s_rawend & (MAX_RAW_SAMPLES - 1);
                snd.s_rawend = snd.s_rawend.wrapping_add(1);
                snd.s_rawsamples[dst as usize].left = (*d16.offset(i * 2) as c_int).wrapping_mul(intVolume);
                snd.s_rawsamples[dst as usize].right = (*d16.offset(i * 2 + 1) as c_int).wrapping_mul(intVolume);
            }
        } else {
            let mut i: c_int = 0;
            loop {
                src = c_ftoi(i as f32 * scale);
                if src >= samples {
                    break;
                }
                dst = snd.s_rawend & (MAX_RAW_SAMPLES - 1);
                snd.s_rawend = snd.s_rawend.wrapping_add(1);
                snd.s_rawsamples[dst as usize].left = (*d16.offset(src as isize * 2) as c_int).wrapping_mul(intVolume);
                snd.s_rawsamples[dst as usize].right =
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
            dst = snd.s_rawend & (MAX_RAW_SAMPLES - 1);
            snd.s_rawend = snd.s_rawend.wrapping_add(1);
            snd.s_rawsamples[dst as usize].left = (*d16.offset(src as isize) as c_int).wrapping_mul(intVolume);
            snd.s_rawsamples[dst as usize].right = (*d16.offset(src as isize) as c_int).wrapping_mul(intVolume);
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
            dst = snd.s_rawend & (MAX_RAW_SAMPLES - 1);
            snd.s_rawend = snd.s_rawend.wrapping_add(1);
            snd.s_rawsamples[dst as usize].left = (*d8.offset(src as isize * 2) as c_int).wrapping_mul(intVolume);
            snd.s_rawsamples[dst as usize].right = (*d8.offset(src as isize * 2 + 1) as c_int).wrapping_mul(intVolume);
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
            dst = snd.s_rawend & (MAX_RAW_SAMPLES - 1);
            snd.s_rawend = snd.s_rawend.wrapping_add(1);
            snd.s_rawsamples[dst as usize].left = ((*data.offset(src as isize) as c_int) - 128).wrapping_mul(intVolume);
            snd.s_rawsamples[dst as usize].right =
                ((*data.offset(src as isize) as c_int) - 128).wrapping_mul(intVolume);
            i = i.wrapping_add(1);
        }
    }

    if snd.s_rawend > snd.s_soundtime.wrapping_add(MAX_RAW_SAMPLES) {
        com_dprintf!(c!("S_RawSamples: overflowed %i > %i\n"), snd.s_rawend, snd.s_soundtime);
    }
}

//=============================================================================

/// let the sound system know where an entity currently is
pub unsafe fn S_UpdateEntityPosition(entityNum: c_int, origin: *const f32) -> ComResult<()> {
    update_entity_position(SOUND.get(), entityNum, origin)
}

unsafe fn update_entity_position(snd: &mut Sound, entityNum: c_int, origin: *const f32) -> ComResult<()> {
    if entityNum < 0 || entityNum > MAX_GENTITIES {
        return com_err!(ERR_DROP as c_int, c!("S_UpdateEntityPosition: bad entitynum %i"), entityNum);
    }
    // the C writes one past snd.loopSounds for MAX_GENTITIES (see the module doc)
    let Some(l) = loop_sound(snd, entityNum) else { return Ok(()) };
    VectorCopy(&*(origin as *const vec3_t), &mut l.origin);
    Ok(())
}

/// Change the volumes of all the playing sounds for changes in their
/// positions
pub unsafe fn S_Respatialize(entityNum: c_int, head: *const f32, axis: *mut vec3_t, _inwater: c_int) -> ComResult<()> {
    respatialize(SOUND.get(), entityNum, head, axis, _inwater)
}

unsafe fn respatialize(
    snd: &mut Sound,
    entityNum: c_int,
    head: *const f32,
    axis: *mut vec3_t,
    _inwater: c_int,
) -> ComResult<()> {
    let mut origin: vec3_t = [0.0; 3];

    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    snd.listener_number = entityNum;
    VectorCopy(&*(head as *const vec3_t), &mut *addr_of_mut!(snd.listener_origin));
    VectorCopy(&*axis, &mut snd.listener_axis[0]);
    VectorCopy(&*axis.add(1), &mut snd.listener_axis[1]);
    VectorCopy(&*axis.add(2), &mut snd.listener_axis[2]);

    // update spatialization for dynamic sounds
    let mut ch = addr_of_mut!(snd.s_channels) as *mut channel_t;
    for _ in 0..MAX_CHANNELS {
        if (*ch).thesfx.is_none() {
            ch = ch.add(1);
            continue;
        }
        // anything coming from the view entity will always be full volume
        if (*ch).entnum == snd.listener_number {
            (*ch).leftvol = (*ch).master_vol;
            (*ch).rightvol = (*ch).master_vol;
        } else {
            if (*ch).fixed_origin != 0 {
                VectorCopy(&(*ch).origin, &mut origin);
            } else {
                // the C reads past snd.loopSounds for MAX_GENTITIES (see the module doc)
                origin = loop_sound(snd, (*ch).entnum).map(|l| l.origin).unwrap_or([0.0; 3]);
            }

            S_SpatializeOrigin(snd, origin.as_mut_ptr(), (*ch).master_vol, &mut (*ch).leftvol, &mut (*ch).rightvol);
        }
        ch = ch.add(1);
    }

    // add loopsounds
    S_AddLoopSounds(snd);
    Ok(())
}

/// Returns qtrue if any new sounds were started since the last mix
pub unsafe fn S_ScanChannelStarts(snd: &mut Sound) -> c_int {
    let mut newSamples: c_int = 0;
    let mut ch = addr_of_mut!(snd.s_channels) as *mut channel_t;

    for _ in 0..MAX_CHANNELS {
        if (*ch).thesfx.is_none() {
            ch = ch.add(1);
            continue;
        }
        // if this channel was just started this frame,
        // set the sample count to it begins mixing
        // into the very first sample
        if (*ch).startSample == START_SAMPLE_IMMEDIATE {
            (*ch).startSample = snd.s_paintedtime;
            newSamples = 1;
            ch = ch.add(1);
            continue;
        }

        // if it is completely finished by now, clear it
        let length = (*ch).thesfx.get().map_or(0, |sfx| snd.s_knownSfx[sfx].soundLength);
        if (*ch).startSample.wrapping_add(length) <= snd.s_paintedtime {
            S_ChannelFree(snd, ch.offset_from(addr_of!(snd.s_channels) as *const channel_t) as usize);
        }
        ch = ch.add(1);
    }
    newSamples
}

/// Called once each time through the main loop
pub unsafe fn S_Update() -> ComResult<()> {
    update(SOUND.get())
}

unsafe fn update(snd: &mut Sound) -> ComResult<()> {
    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        com_dprintf!(c!("not started or muted\n"));
        return Ok(());
    }

    //
    // debugging output
    //
    if s_show.get().integer() == 2 {
        let mut total: c_int = 0;
        for i in 0..MAX_CHANNELS as usize {
            let ch = &snd.s_channels[i];
            if let Some(sfx) = ch.thesfx.get().filter(|_| ch.leftvol != 0 || ch.rightvol != 0) {
                // the C passes ints to %f (see the module doc)
                com_printf!(
                    c!("%f %f %s\n"),
                    ch.leftvol as f64,
                    ch.rightvol as f64,
                    snd.s_knownSfx[sfx].soundName.as_ptr(),
                );
                total += 1;
            }
        }

        com_printf!(c!("----(%i)---- painted: %i\n"), total, snd.s_paintedtime);
    }

    // add raw data from streamed samples
    S_UpdateBackgroundTrack(snd)?;

    // mix some sound
    S_Update_(snd)?;
    Ok(())
}

pub unsafe fn S_GetSoundtime(snd: &mut Sound) -> ComResult<()> {
    let fullsamples: c_int = snd.dma.samples / snd.dma.channels;

    // it is possible to miscount snd.buffers if it has wrapped twice between
    // calls to S_Update.  Oh well.
    let samplepos = SNDDMA_GetDMAPos();
    if samplepos < snd.oldsamplepos {
        snd.buffers = snd.buffers.wrapping_add(1); // buffer wrapped

        if snd.s_paintedtime > 0x40000000 {
            // time to chop things off to avoid 32 bit limits
            snd.buffers = 0;
            snd.s_paintedtime = fullsamples;
            stop_all_sounds(snd)?;
        }
    }
    snd.oldsamplepos = samplepos;

    snd.s_soundtime = snd.buffers.wrapping_mul(fullsamples).wrapping_add(samplepos / snd.dma.channels);

    if snd.dma.submission_chunk < 256 {
        snd.s_paintedtime = c_ftoi(snd.s_soundtime as f32 + s_mixPreStep.get().value() * snd.dma.speed as f32);
    } else {
        snd.s_paintedtime = snd.s_soundtime.wrapping_add(snd.dma.submission_chunk);
    }
    Ok(())
}

pub unsafe fn S_Update_(snd: &mut Sound) -> ComResult<()> {
    let mut endtime: c_uint;
    let mut ma: f32;
    let op: f32;
    let thisTime: f32;
    let mut sane: f32;

    if snd.s_soundStarted == 0 || snd.s_soundMuted != 0 {
        return Ok(());
    }

    thisTime = Com_Milliseconds() as f32;

    // Updates snd.s_soundtime
    S_GetSoundtime(snd)?;

    if snd.s_soundtime == snd.ot {
        return Ok(());
    }
    snd.ot = snd.s_soundtime;

    // clear any sound effects that end before the current time,
    // and start any new sounds
    S_ScanChannelStarts(snd);

    sane = thisTime - snd.lastTime;
    if sane < 11.0 {
        sane = 11.0; // 85hz
    }

    ma = s_mixahead.get().value() * snd.dma.speed as f32;
    op = (s_mixPreStep.get().value() as f64 + (sane * snd.dma.speed as f32) as f64 * 0.01) as f32;

    if op < ma {
        ma = op;
    }

    // mix ahead of current position
    endtime = c_ftou(snd.s_soundtime as f32 + ma);

    // mix to an even submission block size
    endtime = endtime.wrapping_add(snd.dma.submission_chunk as c_uint).wrapping_sub(1)
        & !((snd.dma.submission_chunk as c_uint).wrapping_sub(1));

    // never mix more than the complete buffer
    let samps: c_int = snd.dma.samples >> (snd.dma.channels - 1);
    if endtime.wrapping_sub(snd.s_soundtime as c_uint) > samps as c_uint {
        endtime = (snd.s_soundtime as c_uint).wrapping_add(samps as c_uint);
    }

    SNDDMA_BeginPainting();

    S_PaintChannels(snd, endtime as c_int);

    SNDDMA_Submit();

    snd.lastTime = thisTime;
    Ok(())
}

/*
===============================================================================

console functions

===============================================================================
*/

pub unsafe fn S_Play_f() -> ComResult<()> {
    play_f(SOUND.get())?;
    Ok(())
}

unsafe fn play_f(snd: &mut Sound) -> ComResult<()> {
    let mut name = [0 as c_char; 256];

    let mut i: c_int = 1;
    while i < Cmd_Argc() {
        if Q_strrchr(Cmd_Argv(i), b'.' as c_int).is_null() {
            com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("%s.wav"), Cmd_Argv(1));
        } else {
            Q_strncpyz(name.as_mut_ptr(), Cmd_Argv(i), name.len() as c_int);
        }
        let h = register_sound(snd, name.as_ptr(), 0)?;
        if h != 0 {
            start_local_sound(snd, h, CHAN_LOCAL_SOUND as c_int)?;
        }
        i += 1;
    }
    Ok(())
}

pub unsafe fn S_Music_f() -> ComResult<()> {
    music_f(SOUND.get())?;
    Ok(())
}

unsafe fn music_f(snd: &mut Sound) -> ComResult<()> {
    let c = Cmd_Argc();

    if c == 2 {
        start_background_track(snd, Cmd_Argv(1), Cmd_Argv(1))?;
        snd.s_backgroundLoop[0] = 0;
    } else if c == 3 {
        start_background_track(snd, Cmd_Argv(1), Cmd_Argv(2))?;
    } else {
        com_printf!(c!("music <musicfile> [loopfile]\n"));
    }
    Ok(())
}

pub unsafe fn S_SoundList_f() -> ComResult<()> {
    sound_list_f(SOUND.get());
    Ok(())
}

unsafe fn sound_list_f(snd: &mut Sound) {
    let types: [*const c_char; 4] = [c!("16bit"), c!("adpcm"), c!("daub4"), c!("mulaw")];
    let mem: [*const c_char; 2] = [c!("paged out"), c!("resident ")];

    let mut total: c_int = 0;
    for i in 0..snd.s_numSfx.max(0) as usize {
        let sfx = &snd.s_knownSfx[i];
        let size = sfx.soundLength;
        total = total.wrapping_add(size);
        com_printf!(
            c!("%6i[%s] : %s[%s]\n"),
            size,
            types[sfx.soundCompressionMethod as usize],
            sfx.soundName.as_ptr(),
            mem[sfx.inMemory as usize],
        );
    }
    com_printf!(c!("Total resident: %i\n"), total);
    S_DisplayFreeMemory(&snd.mem);
}

/*
===============================================================================

background music functions

===============================================================================
*/

pub unsafe fn FGetLittleLong(f: fileHandle_t) -> ComResult<c_int> {
    let mut v: c_int = 0;
    FS_Read(addr_of_mut!(v) as *mut c_void, size_of::<c_int>() as c_int, f)?;
    Ok(LittleLong(v))
}

pub unsafe fn FGetLittleShort(f: fileHandle_t) -> ComResult<c_int> {
    let mut v: i16 = 0;
    FS_Read(addr_of_mut!(v) as *mut c_void, size_of::<i16>() as c_int, f)?;
    Ok(LittleShort(v) as c_int)
}

/// returns the length of the data in the chunk, or 0 if not found
pub unsafe fn S_FindWavChunk(f: fileHandle_t, chunk: *mut c_char) -> ComResult<c_int> {
    let mut name = [0 as c_char; 5];

    name[4] = 0;
    let r = FS_Read(name.as_mut_ptr() as *mut c_void, 4, f)?;
    if r != 4 {
        return Ok(0);
    }
    let mut len = FGetLittleLong(f)?;
    if !(0..=0xfffffff).contains(&len) {
        return Ok(0);
    }
    len = (len + 1) & !1; // pad to word boundary
                          //	s_nextWavChunk += len + 8;

    if strcmp(name.as_ptr(), chunk) != 0 {
        return Ok(0);
    }

    Ok(len)
}

pub unsafe fn S_StopBackgroundTrack() -> ComResult<()> {
    stop_background_track(SOUND.get())
}

unsafe fn stop_background_track(snd: &mut Sound) -> ComResult<()> {
    if snd.s_backgroundFile == 0 {
        return Ok(());
    }
    FS_FCloseFile(snd.s_backgroundFile)?;
    snd.s_backgroundFile = 0;
    snd.s_rawend = 0;
    Ok(())
}

pub unsafe fn S_StartBackgroundTrack(intro: *const c_char, loop_: *const c_char) -> ComResult<()> {
    start_background_track(SOUND.get(), intro, loop_)
}

unsafe fn start_background_track(snd: &mut Sound, mut intro: *const c_char, mut loop_: *const c_char) -> ComResult<()> {
    let mut dump = [0 as c_char; 16];
    let mut name = [0 as c_char; MAX_QPATH as usize];

    if intro.is_null() {
        intro = c!("");
    }
    if loop_.is_null() || *loop_ == 0 {
        loop_ = intro;
    }
    com_dprintf!(c!("start_background_track(snd,  %s, %s )\n"), intro, loop_);

    Q_strncpyz(name.as_mut_ptr(), intro, name.len() as c_int - 4);
    COM_DefaultExtension(name.as_mut_ptr(), name.len() as c_int, c!(".wav"));

    if *intro == 0 {
        return Ok(());
    }

    Q_strncpyz(addr_of_mut!(snd.s_backgroundLoop) as *mut c_char, loop_, MAX_QPATH);

    // close the background track, but DON'T reset snd.s_rawend
    // if restarting the same back ground track
    if snd.s_backgroundFile != 0 {
        FS_FCloseFile(snd.s_backgroundFile)?;
        snd.s_backgroundFile = 0;
    }

    //
    // open up a wav file and get all the info
    //
    FS_FOpenFileRead(name.as_ptr(), addr_of_mut!(snd.s_backgroundFile), 1)?;
    if snd.s_backgroundFile == 0 {
        com_printf!(c!("^3WARNING: couldn't open music file %s\n"), name.as_ptr());
        return Ok(());
    }

    // skip the riff wav header

    FS_Read(dump.as_mut_ptr() as *mut c_void, 12, snd.s_backgroundFile)?;

    if S_FindWavChunk(snd.s_backgroundFile, crate::cs!("fmt "))? == 0 {
        com_printf!(c!("No fmt chunk in %s\n"), name.as_ptr());
        FS_FCloseFile(snd.s_backgroundFile)?;
        snd.s_backgroundFile = 0;
        return Ok(());
    }

    // save name for soundinfo
    snd.s_backgroundInfo.format = FGetLittleShort(snd.s_backgroundFile)?;
    snd.s_backgroundInfo.channels = FGetLittleShort(snd.s_backgroundFile)?;
    snd.s_backgroundInfo.rate = FGetLittleLong(snd.s_backgroundFile)?;
    FGetLittleLong(snd.s_backgroundFile)?;
    FGetLittleShort(snd.s_backgroundFile)?;
    snd.s_backgroundInfo.width = FGetLittleShort(snd.s_backgroundFile)? / 8;

    if snd.s_backgroundInfo.format != WAV_FORMAT_PCM {
        FS_FCloseFile(snd.s_backgroundFile)?;
        snd.s_backgroundFile = 0;
        com_printf!(c!("Not a microsoft PCM format wav: %s\n"), name.as_ptr());
        return Ok(());
    }

    if snd.s_backgroundInfo.channels != 2 || snd.s_backgroundInfo.rate != 22050 {
        com_printf!(c!("^3WARNING: music file %s is not 22k stereo\n"), name.as_ptr());
    }

    let len = S_FindWavChunk(snd.s_backgroundFile, crate::cs!("data"))?;
    // the C divides by zero for a frame of 0 bytes (see the module doc)
    let frame = snd.s_backgroundInfo.width.wrapping_mul(snd.s_backgroundInfo.channels);
    if len == 0 || frame == 0 {
        FS_FCloseFile(snd.s_backgroundFile)?;
        snd.s_backgroundFile = 0;
        com_printf!(c!("No data chunk in %s\n"), name.as_ptr());
        return Ok(());
    }

    snd.s_backgroundInfo.samples = len / frame;

    snd.s_backgroundSamples = snd.s_backgroundInfo.samples;
    Ok(())
}

pub unsafe fn S_UpdateBackgroundTrack(snd: &mut Sound) -> ComResult<()> {
    let mut bufferSamples: c_int;
    let mut fileSamples: c_int;
    let mut raw = [0u8; 30000]; // just enough to fit in a mac stack frame
    let mut fileBytes: c_int;
    let mut r: c_int;

    if snd.s_backgroundFile == 0 {
        return Ok(());
    }

    // graeme see if this is OK
    snd.musicVolume = (snd.musicVolume + s_musicVolume.get().value() * 2.0) / 4.0;

    // don't bother playing anything if musicvolume is 0
    if snd.musicVolume <= 0.0 {
        return Ok(());
    }

    // see how many samples should be copied into the raw buffer
    if snd.s_rawend < snd.s_soundtime {
        snd.s_rawend = snd.s_soundtime;
    }

    while snd.s_rawend < snd.s_soundtime.wrapping_add(MAX_RAW_SAMPLES) {
        bufferSamples = MAX_RAW_SAMPLES - (snd.s_rawend.wrapping_sub(snd.s_soundtime));

        // decide how much data needs to be read from the file
        fileSamples = bufferSamples.wrapping_mul(snd.s_backgroundInfo.rate) / snd.dma.speed;

        // don't try and read past the end of the file
        if fileSamples > snd.s_backgroundSamples {
            fileSamples = snd.s_backgroundSamples;
        }

        // our max buffer size
        let frame = snd.s_backgroundInfo.width.wrapping_mul(snd.s_backgroundInfo.channels);
        fileBytes = fileSamples.wrapping_mul(frame);
        if fileBytes as isize as usize > raw.len() {
            fileBytes = raw.len() as c_int;
            fileSamples = fileBytes / frame;
        }

        // (id's Sys_StreamedRead, which on Unix is this FS_Read)
        r = FS_Read(raw.as_mut_ptr() as *mut c_void, fileBytes, snd.s_backgroundFile)?;
        if r != fileBytes {
            com_printf!(c!("StreamedRead failure on music track\n"));
            stop_background_track(snd)?;
            return Ok(());
        }

        // byte swap if needed
        S_ByteSwapRawSamples(fileSamples, snd.s_backgroundInfo.width, snd.s_backgroundInfo.channels, raw.as_ptr());

        // add to raw buffer
        raw_samples(
            snd,
            fileSamples,
            snd.s_backgroundInfo.rate,
            snd.s_backgroundInfo.width,
            snd.s_backgroundInfo.channels,
            raw.as_ptr(),
            snd.musicVolume,
        );

        snd.s_backgroundSamples -= fileSamples;
        if snd.s_backgroundSamples == 0 {
            // loop
            if snd.s_backgroundLoop[0] != 0 {
                FS_FCloseFile(snd.s_backgroundFile)?;
                snd.s_backgroundFile = 0;
                start_background_track(
                    snd,
                    addr_of!(snd.s_backgroundLoop) as *const c_char,
                    addr_of!(snd.s_backgroundLoop) as *const c_char,
                )?;
                if snd.s_backgroundFile == 0 {
                    return Ok(()); // loop failed to restart
                }
            } else {
                snd.s_backgroundFile = 0;
                return Ok(());
            }
        }
    }
    Ok(())
}

pub unsafe fn S_FreeOldestSound(snd: &mut Sound) {
    let mut oldest = Com_Milliseconds();
    let mut used: usize = 0;

    for i in 1..snd.s_numSfx.max(0) as usize {
        let sfx = &snd.s_knownSfx[i];
        if sfx.inMemory != 0 && sfx.lastTimeUsed < oldest {
            used = i;
            oldest = sfx.lastTimeUsed;
        }
    }

    com_dprintf!(c!("S_FreeOldestSound: freeing sound %s\n"), snd.s_knownSfx[used].soundName.as_ptr());

    let mut buffer = snd.s_knownSfx[used].soundData;
    while let Some(b) = buffer.get() {
        buffer = snd.mem.buffer[b].next;
        SND_free(&mut snd.mem, b);
    }
    snd.s_knownSfx[used].inMemory = 0;
    snd.s_knownSfx[used].soundData = Idx::NONE;
}
