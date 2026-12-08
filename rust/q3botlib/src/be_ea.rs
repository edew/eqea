//! be_ea.c: the elementary actions, the bot's input for a frame
//! (movement, view, buttons, and commands sent as client commands).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_memory::{FreeMemory, GetClearedHunkMemory};
use crate::shared::*;

const MAX_USERMOVE: f32 = 400.0;
const ACTION_JUMPEDLASTFRAME: c_int = 128;

#[no_mangle]
pub static mut botinputs: *mut bot_input_t = null_mut();

unsafe fn command(client: c_int, cmd: *mut c_char) {
    (botimport.BotClientCommand.unwrap())(client, cmd);
}

#[no_mangle]
pub unsafe extern "C" fn EA_Say(client: c_int, str_: *mut c_char) {
    command(client, va(c"say %s".as_ptr(), str_));
}

#[no_mangle]
pub unsafe extern "C" fn EA_SayTeam(client: c_int, str_: *mut c_char) {
    command(client, va(c"say_team %s".as_ptr(), str_));
}

#[no_mangle]
pub unsafe extern "C" fn EA_Tell(client: c_int, clientto: c_int, str_: *mut c_char) {
    command(client, va(c"tell %d, %s".as_ptr(), clientto, str_));
}

#[no_mangle]
pub unsafe extern "C" fn EA_UseItem(client: c_int, it: *mut c_char) {
    command(client, va(c"use %s".as_ptr(), it));
}

#[no_mangle]
pub unsafe extern "C" fn EA_DropItem(client: c_int, it: *mut c_char) {
    command(client, va(c"drop %s".as_ptr(), it));
}

#[no_mangle]
pub unsafe extern "C" fn EA_UseInv(client: c_int, inv: *mut c_char) {
    command(client, va(c"invuse %s".as_ptr(), inv));
}

#[no_mangle]
pub unsafe extern "C" fn EA_DropInv(client: c_int, inv: *mut c_char) {
    command(client, va(c"invdrop %s".as_ptr(), inv));
}

#[inline]
unsafe fn bi(client: c_int) -> *mut bot_input_t {
    botinputs.offset(client as isize)
}

#[no_mangle]
pub unsafe extern "C" fn EA_Gesture(client: c_int) {
    (*bi(client)).actionflags |= ACTION_GESTURE;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Command(client: c_int, command_: *mut c_char) {
    command(client, command_);
}

#[no_mangle]
pub unsafe extern "C" fn EA_SelectWeapon(client: c_int, weapon: c_int) {
    (*bi(client)).weapon = weapon;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Attack(client: c_int) {
    (*bi(client)).actionflags |= ACTION_ATTACK;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Talk(client: c_int) {
    (*bi(client)).actionflags |= ACTION_TALK;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Use(client: c_int) {
    (*bi(client)).actionflags |= ACTION_USE;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Respawn(client: c_int) {
    (*bi(client)).actionflags |= ACTION_RESPAWN;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Jump(client: c_int) {
    let bi = bi(client);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_JUMP;
    } else {
        (*bi).actionflags |= ACTION_JUMP;
    }
}

#[no_mangle]
pub unsafe extern "C" fn EA_DelayedJump(client: c_int) {
    let bi = bi(client);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_DELAYEDJUMP;
    } else {
        (*bi).actionflags |= ACTION_DELAYEDJUMP;
    }
}

#[no_mangle]
pub unsafe extern "C" fn EA_Crouch(client: c_int) {
    (*bi(client)).actionflags |= ACTION_CROUCH;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Walk(client: c_int) {
    (*bi(client)).actionflags |= ACTION_WALK;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Action(client: c_int, action: c_int) {
    (*bi(client)).actionflags |= action;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveUp(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEUP;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveDown(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEDOWN;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveForward(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEFORWARD;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveBack(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVEBACK;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveLeft(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVELEFT;
}

#[no_mangle]
pub unsafe extern "C" fn EA_MoveRight(client: c_int) {
    (*bi(client)).actionflags |= ACTION_MOVERIGHT;
}

#[no_mangle]
pub unsafe extern "C" fn EA_Move(client: c_int, dir: *mut f32, mut speed: f32) {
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

#[no_mangle]
pub unsafe extern "C" fn EA_View(client: c_int, viewangles: *mut f32) {
    VectorCopy(viewangles, (*bi(client)).viewangles.as_mut_ptr());
}

#[no_mangle]
pub extern "C" fn EA_EndRegular(_client: c_int, _thinktime: f32) {}

#[no_mangle]
pub unsafe extern "C" fn EA_GetInput(client: c_int, thinktime: f32, input: *mut bot_input_t) {
    let bi = bi(client);
    (*bi).thinktime = thinktime;
    std::ptr::copy(bi, input, 1);
}

#[no_mangle]
pub unsafe extern "C" fn EA_ResetInput(client: c_int) {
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

#[no_mangle]
pub unsafe extern "C" fn EA_Setup() -> c_int {
    //initialize the bot inputs
    botinputs = GetClearedHunkMemory(
        (botlibglobals.maxclients as usize).wrapping_mul(std::mem::size_of::<bot_input_t>()) as _,
    ) as *mut bot_input_t;
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn EA_Shutdown() {
    FreeMemory(botinputs as _);
    botinputs = null_mut();
}
