//! be_ea.c: the elementary actions, the bot's input for a frame
//! (movement, view, buttons, and commands sent as client commands).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_memory::{FreeMemory, GetClearedHunkMemory};
use crate::shared::*;

const MAX_USERMOVE: f32 = 400.0;
const ACTION_JUMPEDLASTFRAME: c_int = 128;

pub(crate) static mut botinputs: *mut bot_input_t = null_mut();

unsafe fn command(client: c_int, cmd: *mut c_char) {
    (botimport.BotClientCommand.unwrap())(client, cmd);
}

pub(crate) unsafe extern "C" fn EA_Say(client: c_int, str_: *mut c_char) {
    command(client, va(c"say %s".as_ptr(), str_));
}

pub(crate) unsafe extern "C" fn EA_SayTeam(client: c_int, str_: *mut c_char) {
    command(client, va(c"say_team %s".as_ptr(), str_));
}

#[inline]
unsafe fn bi(client: c_int) -> *mut bot_input_t {
    botinputs.offset(client as isize)
}

pub(crate) unsafe extern "C" fn EA_Gesture(client: c_int) {
    (*bi(client)).actionflags |= ACTION_GESTURE;
}

pub(crate) unsafe extern "C" fn EA_Command(client: c_int, command_: *mut c_char) {
    command(client, command_);
}

pub(crate) unsafe extern "C" fn EA_SelectWeapon(client: c_int, weapon: c_int) {
    (*bi(client)).weapon = weapon;
}

pub(crate) unsafe extern "C" fn EA_Attack(client: c_int) {
    (*bi(client)).actionflags |= ACTION_ATTACK;
}

pub(crate) unsafe extern "C" fn EA_Talk(client: c_int) {
    (*bi(client)).actionflags |= ACTION_TALK;
}

pub(crate) unsafe extern "C" fn EA_Use(client: c_int) {
    (*bi(client)).actionflags |= ACTION_USE;
}

pub(crate) unsafe extern "C" fn EA_Respawn(client: c_int) {
    (*bi(client)).actionflags |= ACTION_RESPAWN;
}

pub(crate) unsafe extern "C" fn EA_Jump(client: c_int) {
    let bi = bi(client);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_JUMP;
    } else {
        (*bi).actionflags |= ACTION_JUMP;
    }
}

pub(crate) unsafe extern "C" fn EA_DelayedJump(client: c_int) {
    let bi = bi(client);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_DELAYEDJUMP;
    } else {
        (*bi).actionflags |= ACTION_DELAYEDJUMP;
    }
}

pub(crate) unsafe extern "C" fn EA_Crouch(client: c_int) {
    (*bi(client)).actionflags |= ACTION_CROUCH;
}

pub(crate) unsafe fn EA_Walk(client: c_int) {
    (*bi(client)).actionflags |= ACTION_WALK;
}

pub(crate) unsafe extern "C" fn EA_Action(client: c_int, action: c_int) {
    (*bi(client)).actionflags |= action;
}

pub(crate) unsafe extern "C" fn EA_MoveUp(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEUP;
}

pub(crate) unsafe extern "C" fn EA_MoveDown(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEDOWN;
}

pub(crate) unsafe extern "C" fn EA_MoveForward(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEFORWARD;
}

pub(crate) unsafe extern "C" fn EA_MoveBack(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEBACK;
}

pub(crate) unsafe extern "C" fn EA_MoveLeft(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVELEFT;
}

pub(crate) unsafe extern "C" fn EA_MoveRight(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVERIGHT;
}

pub(crate) unsafe extern "C" fn EA_Move(client: c_int, dir: *mut f32, mut speed: f32) {
    let bi = bi(client);
    VectorCopy(dir, (*bi).dir.as_mut_ptr());
    //cap speed
    if speed > MAX_USERMOVE {
        speed = MAX_USERMOVE;
    } else if speed < -MAX_USERMOVE {
        speed = -MAX_USERMOVE;
    }
    (*bi).speed = speed;
}

pub(crate) unsafe extern "C" fn EA_View(client: c_int, viewangles: *mut f32) {
    VectorCopy(viewangles, (*bi(client)).viewangles.as_mut_ptr());
}

pub(crate) extern "C" fn EA_EndRegular(_client: c_int, _thinktime: f32) {}

pub(crate) unsafe extern "C" fn EA_GetInput(client: c_int, thinktime: f32, input: *mut bot_input_t) {
    let bi = bi(client);
    (*bi).thinktime = thinktime;
    std::ptr::copy(bi, input, 1);
}

pub(crate) unsafe extern "C" fn EA_ResetInput(client: c_int) {
    let bi = bi(client);
    (*bi).actionflags &= !ACTION_JUMPEDLASTFRAME;

    (*bi).thinktime = 0.0;
    VectorClear((*bi).dir.as_mut_ptr());
    (*bi).speed = 0.0;
    let jumped = (*bi).actionflags & ACTION_JUMP;
    (*bi).actionflags = 0;
    if jumped != 0 {
        (*bi).actionflags |= ACTION_JUMPEDLASTFRAME;
    }
}

pub(crate) unsafe fn EA_Setup() -> c_int {
    //initialize the bot inputs
    botinputs = GetClearedHunkMemory(
        (botlibglobals.maxclients as usize).wrapping_mul(std::mem::size_of::<bot_input_t>()) as _,
    ) as *mut bot_input_t;
    BLERR_NOERROR
}

pub(crate) unsafe fn EA_Shutdown() {
    FreeMemory(botinputs as _);
    botinputs = null_mut();
}
