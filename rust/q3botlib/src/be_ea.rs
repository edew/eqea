//! be_ea.c: the elementary actions, the bot's input for a frame
//! (movement, view, buttons, and commands sent as client commands).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_memory::{FreeMemory, GetClearedHunkMemory};
use crate::shared::*;

const MAX_USERMOVE: f32 = 400.0;
const ACTION_JUMPEDLASTFRAME: c_int = 128;

/// be_ea.c's globals: the subsystem's state, taken from
/// [`EASTATE`] by its entry points and passed down as the last parameter.
pub struct EaState {
    pub botinputs: *mut bot_input_t,
}

impl EaState {
    pub const fn new() -> Self {
        EaState {
            botinputs: null_mut(),
        }
    }
}

pub static EASTATE: q3shared::global::Global<EaState> = q3shared::global::Global::new(EaState::new());


unsafe fn command(client: c_int, cmd: *mut c_char) {
    botimport().BotClientCommand(client, cmd);
}

pub(crate) unsafe fn EA_Say(client: c_int, str_: *mut c_char) {
    command(client, va!(c"say %s".as_ptr(), str_));
}

pub(crate) unsafe fn EA_SayTeam(client: c_int, str_: *mut c_char) {
    command(client, va!(c"say_team %s".as_ptr(), str_));
}

#[inline]
unsafe fn bi(client: c_int, eastate: &mut EaState) -> *mut bot_input_t {
    eastate.botinputs.offset(client as isize)
}

pub(crate) unsafe fn ea_gesture(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_GESTURE;
}

/// `ea_gesture` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Gesture(client: c_int)  {
    ea_gesture(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn EA_Command(client: c_int, command_: *mut c_char) {
    command(client, command_);
}

pub(crate) unsafe fn ea_select_weapon(client: c_int, weapon: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).weapon = weapon;
}

/// `ea_select_weapon` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_SelectWeapon(client: c_int, weapon: c_int)  {
    ea_select_weapon(client, weapon, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_attack(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_ATTACK;
}

/// `ea_attack` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Attack(client: c_int)  {
    ea_attack(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_talk(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_TALK;
}

/// `ea_talk` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Talk(client: c_int)  {
    ea_talk(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_use(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_USE;
}

/// `ea_use` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Use(client: c_int)  {
    ea_use(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_respawn(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_RESPAWN;
}

/// `ea_respawn` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Respawn(client: c_int)  {
    ea_respawn(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_jump(client: c_int, eastate: &mut EaState) {
    let bi = bi(client, eastate);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_JUMP;
    } else {
        (*bi).actionflags |= ACTION_JUMP;
    }
}

/// `ea_jump` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Jump(client: c_int)  {
    ea_jump(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_delayed_jump(client: c_int, eastate: &mut EaState) {
    let bi = bi(client, eastate);
    if (*bi).actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        (*bi).actionflags &= !ACTION_DELAYEDJUMP;
    } else {
        (*bi).actionflags |= ACTION_DELAYEDJUMP;
    }
}

/// `ea_delayed_jump` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_DelayedJump(client: c_int)  {
    ea_delayed_jump(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_crouch(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_CROUCH;
}

/// `ea_crouch` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Crouch(client: c_int)  {
    ea_crouch(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_walk(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_WALK;
}

/// `ea_walk` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Walk(client: c_int)  {
    ea_walk(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_action(client: c_int, action: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= action;
}

/// `ea_action` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Action(client: c_int, action: c_int)  {
    ea_action(client, action, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_up(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVEUP;
}

/// `ea_move_up` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveUp(client: c_int)  {
    ea_move_up(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_down(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVEDOWN;
}

/// `ea_move_down` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveDown(client: c_int)  {
    ea_move_down(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_forward(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVEFORWARD;
}

/// `ea_move_forward` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveForward(client: c_int)  {
    ea_move_forward(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_back(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVEBACK;
}

/// `ea_move_back` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveBack(client: c_int)  {
    ea_move_back(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_left(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVELEFT;
}

/// `ea_move_left` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveLeft(client: c_int)  {
    ea_move_left(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move_right(client: c_int, eastate: &mut EaState) {
    (*bi(client, eastate)).actionflags |= ACTION_MOVERIGHT;
}

/// `ea_move_right` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_MoveRight(client: c_int)  {
    ea_move_right(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_move(client: c_int, dir: *mut f32, mut speed: f32, eastate: &mut EaState) {
    let bi = bi(client, eastate);
    VectorCopy(dir, (*bi).dir.as_mut_ptr());
    //cap speed
    if speed > MAX_USERMOVE {
        speed = MAX_USERMOVE;
    } else if speed < -MAX_USERMOVE {
        speed = -MAX_USERMOVE;
    }
    (*bi).speed = speed;
}

/// `ea_move` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Move(client: c_int, dir: *mut f32, speed: f32)  {
    ea_move(client, dir, speed, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_view(client: c_int, viewangles: *mut f32, eastate: &mut EaState) {
    VectorCopy(viewangles, (*bi(client, eastate)).viewangles.as_mut_ptr());
}

/// `ea_view` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_View(client: c_int, viewangles: *mut f32)  {
    ea_view(client, viewangles, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) fn EA_EndRegular(_client: c_int, _thinktime: f32) {}

pub(crate) unsafe fn ea_get_input(client: c_int, thinktime: f32, input: *mut bot_input_t, eastate: &mut EaState) {
    let bi = bi(client, eastate);
    (*bi).thinktime = thinktime;
    std::ptr::copy(bi, input, 1);
}

/// `ea_get_input` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_GetInput(client: c_int, thinktime: f32, input: *mut bot_input_t)  {
    ea_get_input(client, thinktime, input, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_reset_input(client: c_int, eastate: &mut EaState) {
    let bi = bi(client, eastate);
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

/// `ea_reset_input` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_ResetInput(client: c_int)  {
    ea_reset_input(client, unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_setup(eastate: &mut EaState) -> c_int {
    //initialize the bot inputs
    eastate.botinputs = GetClearedHunkMemory(
        (botlibglobals.maxclients as usize).wrapping_mul(std::mem::size_of::<bot_input_t>()) as _,
    ) as *mut bot_input_t;
    BLERR_NOERROR
}

/// `ea_setup` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Setup() -> c_int {
    ea_setup(unsafe { crate::be_ea::EASTATE.get() })
}

pub(crate) unsafe fn ea_shutdown(eastate: &mut EaState) {
    FreeMemory(eastate.botinputs as _);
    eastate.botinputs = null_mut();
}

/// `ea_shutdown` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn EA_Shutdown()  {
    ea_shutdown(unsafe { crate::be_ea::EASTATE.get() })
}
